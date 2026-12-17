//! Streams that reconnect on their own.

use std::collections::VecDeque;
use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::types::{BasketRequest, BookIdentifier, MatchId, PublicQuoteRequest};
use crate::ws::{BasketSubscription, EventStream, RfqMatch, RfqSubscription, WsEvent};
use crate::{Client, Error, Result};

const FIRST_PAUSE: Duration = Duration::from_secs(1);
const MAX_PAUSE: Duration = Duration::from_secs(30);

/// Allowance for clock skew when replaying matches.
const REPLAY_MARGIN: chrono::TimeDelta = chrono::TimeDelta::seconds(30);

const MATCHES_PAGE: u32 = 100;
const RECENT_MATCHES: usize = 1024;

/// An item of a [`ReconnectingUserStream`].
#[derive(Debug, Clone)]
#[non_exhaustive]
#[allow(clippy::large_enum_variant)]
pub enum UserStreamItem {
    Event(WsEvent),
    /// The stream dropped and reconnected. RFQ matches made in the gap follow
    /// as events; other events from the gap are lost.
    Reconnected,
}

/// [`Client::user_stream`] wrapped with reconnection: connection drops are
/// healed by minting a fresh ticket, while errors reconnecting cannot fix (a
/// revoked credential, an undecodable frame) are returned.
#[derive(Debug)]
pub struct ReconnectingUserStream {
    client: Client,
    inner: EventStream,
    pending: VecDeque<UserStreamItem>,
    last_event_at: DateTime<Utc>,
    recent_matches: VecDeque<MatchId>,
}

impl ReconnectingUserStream {
    pub(crate) fn new(client: Client, inner: EventStream) -> Self {
        ReconnectingUserStream {
            client,
            inner,
            pending: VecDeque::new(),
            last_event_at: now(),
            recent_matches: VecDeque::with_capacity(RECENT_MATCHES),
        }
    }

    /// The next item; reconnects instead of ending when the connection
    /// closes or fails. Each RFQ match is returned once.
    pub async fn next_event(&mut self) -> Result<UserStreamItem> {
        loop {
            if let Some(item) = self.pending.pop_front() {
                return Ok(item);
            }

            match self.inner.next_event().await {
                Some(Ok(event)) => {
                    self.last_event_at = now();

                    if let WsEvent::RfqMatch(rfq_match) = &event
                        && !self.remember(rfq_match.match_id)
                    {
                        continue;
                    }

                    return Ok(UserStreamItem::Event(event));
                }
                Some(Err(Error::Ws(_))) | None => self.resume().await?,
                Some(Err(error)) => return Err(error),
            }
        }
    }

    async fn resume(&mut self) -> Result<()> {
        let since = self.last_event_at - REPLAY_MARGIN;
        let client = &self.client;

        let (inner, missed) = reconnect(|| async move {
            let inner = client.user_stream().await?;
            let missed = matches_since(client, since).await?;

            Ok((inner, missed))
        })
        .await?;

        self.inner = inner;
        self.pending.push_back(UserStreamItem::Reconnected);

        for rfq_match in missed {
            if self.remember(rfq_match.match_id) {
                self.pending
                    .push_back(UserStreamItem::Event(WsEvent::RfqMatch(rfq_match)));
            }
        }

        Ok(())
    }

    /// Records a match id; false if it was already recorded.
    fn remember(&mut self, match_id: MatchId) -> bool {
        if self.recent_matches.contains(&match_id) {
            return false;
        }

        if self.recent_matches.len() == RECENT_MATCHES {
            self.recent_matches.pop_front();
        }
        self.recent_matches.push_back(match_id);

        true
    }
}

/// [`Client::rfq_stream`] wrapped with reconnection.
#[derive(Debug)]
pub struct ReconnectingRfqSubscription {
    client: Client,
    markets: Vec<BookIdentifier>,
    inner: RfqSubscription,
}

impl ReconnectingRfqSubscription {
    pub(crate) fn new(
        client: Client,
        markets: Vec<BookIdentifier>,
        inner: RfqSubscription,
    ) -> Self {
        ReconnectingRfqSubscription {
            client,
            markets,
            inner,
        }
    }

    /// As [`RfqSubscription::next_request`], reconnecting instead of ending.
    /// A request is not returned again after a reconnect.
    pub async fn next_request(&mut self) -> Result<PublicQuoteRequest> {
        loop {
            match self.inner.next_request().await {
                Some(Ok(request)) => return Ok(request),
                Some(Err(Error::Ws(_))) | None => {
                    let client = &self.client;
                    let markets = &self.markets;

                    let mut inner = reconnect(|| client.rfq_stream(markets)).await?;
                    inner.inherit_seen(std::mem::take(&mut self.inner.seen));
                    self.inner = inner;
                }
                Some(Err(error)) => return Err(error),
            }
        }
    }
}

/// [`Client::basket_stream`] wrapped with reconnection.
#[derive(Debug)]
pub struct ReconnectingBasketSubscription {
    client: Client,
    inner: BasketSubscription,
}

impl ReconnectingBasketSubscription {
    pub(crate) fn new(client: Client, inner: BasketSubscription) -> Self {
        ReconnectingBasketSubscription { client, inner }
    }

    /// As [`BasketSubscription::next_request`], reconnecting instead of
    /// ending. A request is not returned again after a reconnect.
    pub async fn next_request(&mut self) -> Result<BasketRequest> {
        loop {
            match self.inner.next_request().await {
                Some(Ok(request)) => return Ok(request),
                Some(Err(Error::Ws(_))) | None => {
                    let client = &self.client;

                    let mut inner = reconnect(|| client.basket_stream()).await?;
                    inner.inherit_seen(std::mem::take(&mut self.inner.seen));
                    self.inner = inner;
                }
                Some(Err(error)) => return Err(error),
            }
        }
    }
}

/// Calls `connect` after a pause until it succeeds or fails in a way retrying
/// cannot fix, doubling the pause up to [`MAX_PAUSE`].
async fn reconnect<T, F, Fut>(mut connect: F) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let mut pause = FIRST_PAUSE;

    loop {
        tokio::time::sleep(pause).await;

        match connect().await {
            Err(error) if retryable(&error) => pause = (pause * 2).min(MAX_PAUSE),
            result => return result,
        }
    }
}

fn retryable(error: &Error) -> bool {
    match error {
        Error::Transport(_) | Error::Ws(_) => true,
        Error::Api { status, .. } => *status == 429 || *status >= 500,
        _ => false,
    }
}

/// The user's RFQ matches created at or after `since`, oldest first.
async fn matches_since(client: &Client, since: DateTime<Utc>) -> Result<Vec<RfqMatch>> {
    let mut matches = Vec::new();
    let mut cursor: Option<String> = None;

    loop {
        let page = client
            .get_user_matches(None, None, cursor.as_deref(), Some(MATCHES_PAGE))
            .await?;

        let before = matches.len();
        matches.extend(
            page.items
                .into_iter()
                .take_while(|rfq_match| rfq_match.created_at >= since)
                .map(RfqMatch::from),
        );

        let full_page = matches.len() - before == MATCHES_PAGE as usize;
        match page.next_cursor {
            Some(next) if full_page => cursor = Some(next),
            _ => break,
        }
    }

    matches.reverse();

    Ok(matches)
}

fn now() -> DateTime<Utc> {
    DateTime::from(std::time::SystemTime::now())
}
