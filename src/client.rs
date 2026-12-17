use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Method;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

#[cfg(feature = "ws")]
use crate::types::BasketQuote;
use crate::types::{
    AcceptBasketResponse, ApiKeySummary, AssetId, AuditEvent, B256, BalanceResponse,
    BookIdentifier, CashResponse, Chain, ConversionRequest, ConversionResponse,
    CreateApiKeyRequest, CreateApiKeyResponse, CreateDepositAddressRequest, CreateQuoteBody,
    DepositAddress, ErrorResponse, GetBasketQuotesResponse, GetDepositAddressesResponse,
    GetMarketsResponse, GetQuotesByRequestResponse, GetResolvedResponse, HoldingsBody, LedgerEntry,
    LedgerQuery, LoginRequest, LoginResponse, MarginAccount, OfferQuoteResponse, Page,
    PublicQuoteRequest, QuoteBasketBody, QuoteId, RequestBasketBody, RequestId, RequestQuoteBody,
    RequestQuoteResponse, SignupRequest, SignupResponse, SuggestBasketResponse, TokenHolding,
    TokensBody, U256, UsdcBalanceResponse, UserBasketRequest, UserQuote, UserRfqMatch,
    ValueHoldingsResponse, Venue, VenueBalance, WhoamiResponse, WithdrawRequest, WithdrawResponse,
    WithdrawalRecord, WsTicketResponse,
};
use crate::{Error, Result};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// The production REST endpoint.
pub const PRODUCTION_URL: &str = "https://api.symbiosis.markets";

/// The production websocket endpoint.
pub const PRODUCTION_WS_URL: &str = "wss://api.symbiosis.markets";

/// A credential for authenticated endpoints.
#[derive(Clone)]
pub enum Credential {
    Session { token: String },
    ApiKey { key_id: String, secret: Vec<u8> },
}

impl Credential {
    /// A session token from [`Client::login`].
    pub fn session(token: impl Into<String>) -> Self {
        Credential::Session {
            token: token.into(),
        }
    }

    /// An API key id and secret from [`Client::create_api_key`].
    pub fn api_key(key_id: impl Into<String>, secret: impl Into<Vec<u8>>) -> Self {
        Credential::ApiKey {
            key_id: key_id.into(),
            secret: secret.into(),
        }
    }
}

/// Redacted so a credential can never leak through logs.
impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Credential::Session { .. } => f.write_str("Credential::Session { .. }"),
            Credential::ApiKey { key_id, .. } => f
                .debug_struct("Credential::ApiKey")
                .field("key_id", key_id)
                .finish_non_exhaustive(),
        }
    }
}

#[derive(Debug)]
pub struct ClientBuilder {
    base_url: String,
    #[cfg(feature = "ws")]
    ws_url: Option<String>,
    credential: Option<Credential>,
    timeout: Duration,
    http: Option<reqwest::Client>,
}

impl ClientBuilder {
    pub fn credential(mut self, credential: Credential) -> Self {
        self.credential = Some(credential);
        self
    }

    /// Base url of the websocket service, e.g. `wss://ws.symbiosis.markets`.
    /// Required by the stream methods.
    #[cfg(feature = "ws")]
    pub fn ws_url(mut self, ws_url: impl Into<String>) -> Self {
        self.ws_url = Some(trim_trailing_slash(ws_url.into()));
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Supply a preconfigured [`reqwest::Client`], for proxies or connection
    /// tuning. Overrides [`Self::timeout`].
    pub fn http_client(mut self, http: reqwest::Client) -> Self {
        self.http = Some(http);
        self
    }

    pub fn build(self) -> Result<Client> {
        if !self.base_url.starts_with("http://") && !self.base_url.starts_with("https://") {
            return Err(Error::InvalidUrl(self.base_url));
        }

        let http = match self.http {
            Some(http) => http,
            None => reqwest::Client::builder()
                .timeout(self.timeout)
                .build()
                .map_err(Error::Transport)?,
        };

        Ok(Client {
            base_url: self.base_url,
            #[cfg(feature = "ws")]
            ws_url: self.ws_url,
            credential: self.credential,
            http,
        })
    }
}

/// A client for the Symbiosis API.
///
/// Cheap to clone; clones share the underlying connection pool.
#[derive(Debug, Clone)]
pub struct Client {
    base_url: String,
    #[cfg(feature = "ws")]
    ws_url: Option<String>,
    credential: Option<Credential>,
    http: reqwest::Client,
}

impl Client {
    pub fn builder(base_url: impl Into<String>) -> ClientBuilder {
        ClientBuilder {
            base_url: trim_trailing_slash(base_url.into()),
            #[cfg(feature = "ws")]
            ws_url: None,
            credential: None,
            timeout: DEFAULT_TIMEOUT,
            http: None,
        }
    }

    /// A builder preconfigured with the production endpoints.
    pub fn production() -> ClientBuilder {
        let builder = Client::builder(PRODUCTION_URL);
        #[cfg(feature = "ws")]
        let builder = builder.ws_url(PRODUCTION_WS_URL);

        builder
    }

    /// A client authenticated from the environment: the API key in
    /// `SYMBIOSIS_API_KEY_ID` and `SYMBIOSIS_API_KEY_SECRET`, and the
    /// production endpoints unless `SYMBIOSIS_API_URL` (and, with the `ws`
    /// feature, `SYMBIOSIS_WS_URL`) override them.
    pub fn from_env() -> Result<Client> {
        let key_id = env_var("SYMBIOSIS_API_KEY_ID")?;
        let secret = env_var("SYMBIOSIS_API_KEY_SECRET")?;

        let base_url =
            std::env::var("SYMBIOSIS_API_URL").unwrap_or_else(|_| PRODUCTION_URL.to_owned());
        let builder = Client::builder(base_url);
        #[cfg(feature = "ws")]
        let builder = builder.ws_url(
            std::env::var("SYMBIOSIS_WS_URL").unwrap_or_else(|_| PRODUCTION_WS_URL.to_owned()),
        );

        builder
            .credential(Credential::api_key(key_id, secret))
            .build()
    }

    /// A clone of this client using `credential`, keeping the endpoints,
    /// timeout, and connection pool.
    pub fn with_credential(&self, credential: Credential) -> Client {
        let mut client = self.clone();
        client.credential = Some(credential);

        client
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    // Auth

    /// Create an account. Does not authenticate the client; follow with
    /// [`Self::login`].
    pub async fn signup(&self, email: &str, password: &str) -> Result<SignupResponse> {
        let body = SignupRequest {
            email: email.to_owned(),
            password: password.to_owned(),
        };

        self.request(Method::POST, "/auth/signup", Some(&body), false)
            .await
    }

    /// Exchange an email and password for a session token. The token is
    /// returned, not installed; build a new client with
    /// [`Credential::session`] to use it.
    pub async fn login(&self, email: &str, password: &str) -> Result<LoginResponse> {
        let body = LoginRequest {
            email: email.to_owned(),
            password: password.to_owned(),
        };

        self.request(Method::POST, "/auth/login", Some(&body), false)
            .await
    }

    /// The account and credential behind the client's requests.
    pub async fn whoami(&self) -> Result<WhoamiResponse> {
        self.request(Method::GET, "/auth/whoami", None::<&()>, true)
            .await
    }

    /// List the user's API keys. Requires a session credential.
    pub async fn list_api_keys(&self) -> Result<Vec<ApiKeySummary>> {
        self.request(Method::GET, "/auth/api-keys", None::<&()>, true)
            .await
    }

    /// Mint an API key. The response is the only time the raw secret is
    /// returned. Requires a session credential.
    pub async fn create_api_key(&self, body: &CreateApiKeyRequest) -> Result<CreateApiKeyResponse> {
        self.request(Method::POST, "/auth/api-keys", Some(body), true)
            .await
    }

    /// Revoke one of the user's API keys. Requires a session credential.
    pub async fn revoke_api_key(&self, api_key_id: &str) -> Result<()> {
        let path = format!("/auth/api-keys/{api_key_id}");

        self.request_empty(Method::DELETE, &path, None::<&()>).await
    }

    /// List the user's audit log events. Requires a session credential.
    pub async fn list_audit_events(&self) -> Result<Vec<AuditEvent>> {
        self.request(Method::GET, "/auth/audit-log", None::<&()>, true)
            .await
    }

    /// Mint a websocket ticket: read-only from a session credential, scoped
    /// from an API key credential.
    pub async fn ws_ticket(&self) -> Result<WsTicketResponse> {
        let path = match self.credential {
            Some(Credential::Session { .. }) => "/auth/ws-ticket",
            Some(Credential::ApiKey { .. }) => "/auth/ws-ticket/signed",
            None => return Err(Error::MissingCredential),
        };

        self.request(Method::POST, path, None::<&()>, true).await
    }

    // Custody

    pub async fn create_deposit_address(&self, chain: Chain) -> Result<DepositAddress> {
        let body = CreateDepositAddressRequest { chain };

        self.request(
            Method::POST,
            "/custody/create-deposit-address",
            Some(&body),
            true,
        )
        .await
    }

    pub async fn get_deposit_addresses(&self) -> Result<GetDepositAddressesResponse> {
        self.request(
            Method::GET,
            "/custody/get-deposit-addresses",
            None::<&()>,
            true,
        )
        .await
    }

    /// Queue a withdrawal to an external address. Requires the `withdraw`
    /// scope.
    pub async fn withdraw(&self, body: &WithdrawRequest) -> Result<WithdrawResponse> {
        self.request(Method::POST, "/custody/withdraw", Some(body), true)
            .await
    }

    /// One page of the user's withdrawals, newest first, optionally only
    /// `withdrawal_id`.
    pub async fn get_withdrawals(
        &self,
        withdrawal_id: Option<Uuid>,
        last_cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<WithdrawalRecord>> {
        let mut query = QueryString::new("/custody/get-withdrawals");
        if let Some(withdrawal_id) = withdrawal_id {
            query.push("withdrawal_id", &withdrawal_id.to_string());
        }
        query.push_page(last_cursor, limit);

        self.request(Method::GET, &query.path, None::<&()>, true)
            .await
    }

    /// Split `amount` USDC into `amount` of each outcome token of a market.
    /// Balances move as soon as the call returns. Requires the `trade` scope.
    pub async fn split(
        &self,
        venue: Venue,
        condition_id: B256,
        amount: U256,
    ) -> Result<ConversionResponse> {
        let body = ConversionRequest {
            venue,
            condition_id,
            amount,
        };

        self.request(Method::POST, "/custody/split", Some(&body), true)
            .await
    }

    /// Merge `amount` of each outcome token of a market into `amount` USDC.
    /// Balances move as soon as the call returns. Requires the `trade` scope.
    pub async fn merge(
        &self,
        venue: Venue,
        condition_id: B256,
        amount: U256,
    ) -> Result<ConversionResponse> {
        let body = ConversionRequest {
            venue,
            condition_id,
            amount,
        };

        self.request(Method::POST, "/custody/merge", Some(&body), true)
            .await
    }

    /// The user's balance in one market. Reserved amounts are reported as
    /// `pending_balance`.
    pub async fn get_balance(&self, venue: Venue, asset_id: AssetId) -> Result<BalanceResponse> {
        let path = format!("/custody/get-balance?venue={venue}&asset_id={asset_id}");

        self.request(Method::GET, &path, None::<&()>, true).await
    }

    /// One page of the user's market balances, optionally filtered by venue
    /// and asset ids.
    pub async fn get_balances(
        &self,
        venue: Option<Venue>,
        asset_ids: &[AssetId],
        last_cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<VenueBalance>> {
        let mut query = QueryString::new("/custody/get-balances");
        if let Some(venue) = venue {
            query.push("venue", venue.as_str());
        }
        if !asset_ids.is_empty() {
            let joined = asset_ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            query.push("asset_ids", &joined);
        }
        query.push_page(last_cursor, limit);

        self.request(Method::GET, &query.path, None::<&()>, true)
            .await
    }

    /// One page of the user's balance journal, newest first.
    pub async fn get_ledger(&self, filter: &LedgerQuery) -> Result<Page<LedgerEntry>> {
        let mut query = QueryString::new("/custody/get-ledger");
        if let Some(usdc) = filter.usdc {
            query.push("usdc", if usdc { "true" } else { "false" });
        }
        if let Some(asset_id) = filter.asset_id {
            query.push("asset_id", &asset_id.to_string());
        }
        if let Some(account) = filter.account {
            query.push("account", &wire_name(&account)?);
        }
        if let Some(direction) = filter.direction {
            query.push("direction", &wire_name(&direction)?);
        }
        if !filter.reasons.is_empty() {
            let reasons = filter
                .reasons
                .iter()
                .map(wire_name)
                .collect::<Result<Vec<_>>>()?;
            query.push("reasons", &reasons.join(","));
        }
        if let Some(min_amount) = filter.min_amount {
            query.push("min_amount", &min_amount.to_string());
        }
        if let Some(max_amount) = filter.max_amount {
            query.push("max_amount", &max_amount.to_string());
        }
        if let Some(from) = filter.from {
            query.push("from", &from.to_rfc3339());
        }
        if let Some(to) = filter.to {
            query.push("to", &to.to_rfc3339());
        }
        query.push_page(filter.last_cursor.as_deref(), filter.limit);

        self.request(Method::GET, &query.path, None::<&()>, true)
            .await
    }

    pub async fn get_usdc_balance(&self) -> Result<UsdcBalanceResponse> {
        self.request(Method::GET, "/custody/get-usdc-balance", None::<&()>, true)
            .await
    }

    // RFQ

    /// Create a quote request.
    pub async fn request_quote(&self, body: &RequestQuoteBody) -> Result<RequestQuoteResponse> {
        self.request(Method::POST, "/rfq/request", Some(body), true)
            .await
    }

    /// Cancel one of the user's open requests.
    pub async fn cancel_request(&self, request_id: RequestId) -> Result<()> {
        let body = serde_json::json!({ "request_id": request_id });

        self.request_empty(Method::DELETE, "/rfq/request", Some(&body))
            .await
    }

    /// One page of the open requests for a venue and asset. Both filters
    /// are optional; identifiers are hex and enum strings, so no encoding is
    /// needed.
    pub async fn get_open_requests(
        &self,
        venue: Option<Venue>,
        asset_id: Option<AssetId>,
        last_cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<PublicQuoteRequest>> {
        let mut query = QueryString::new("/rfq/request");
        query.push_market(venue, asset_id);
        query.push_page(last_cursor, limit);

        self.request(Method::GET, &query.path, None::<&()>, true)
            .await
    }

    /// One page of the user's open requests.
    pub async fn get_user_requests(
        &self,
        last_cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<PublicQuoteRequest>> {
        let mut query = QueryString::new("/rfq/get-requests");
        query.push_page(last_cursor, limit);

        self.request(Method::GET, &query.path, None::<&()>, true)
            .await
    }

    /// Get the open quotes for one of the user's requests.
    pub async fn get_quotes(&self, request_id: RequestId) -> Result<GetQuotesByRequestResponse> {
        let path = format!("/rfq/quote?request_id={request_id}");

        self.request(Method::GET, &path, None::<&()>, true).await
    }

    /// One page of the quotes the user has made, across requests, newest
    /// first.
    pub async fn get_user_quotes(
        &self,
        venue: Option<Venue>,
        asset_id: Option<AssetId>,
        last_cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<UserQuote>> {
        let mut query = QueryString::new("/rfq/get-quotes");
        query.push_market(venue, asset_id);
        query.push_page(last_cursor, limit);

        self.request(Method::GET, &query.path, None::<&()>, true)
            .await
    }

    /// One page of the user's matches, on either side of the trade, newest
    /// first.
    pub async fn get_user_matches(
        &self,
        venue: Option<Venue>,
        asset_id: Option<AssetId>,
        last_cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<UserRfqMatch>> {
        let mut query = QueryString::new("/rfq/matches");
        query.push_market(venue, asset_id);
        query.push_page(last_cursor, limit);

        self.request(Method::GET, &query.path, None::<&()>, true)
            .await
    }

    /// Quote an open request. `price` is scaled by
    /// [`crate::types::SCALE_FACTOR`].
    pub async fn create_quote(
        &self,
        request_id: RequestId,
        price: u64,
    ) -> Result<OfferQuoteResponse> {
        let body = CreateQuoteBody { request_id, price };

        self.request(Method::POST, "/rfq/quote", Some(&body), true)
            .await
    }

    /// Quote an open request to buy without holding the tokens it buys. They
    /// are split out of USDC if the quote is accepted, which leaves the
    /// quoter the market's other token. Reserves the USDC the split takes
    /// beyond what the sale pays. A request to sell is quoted as
    /// [`Client::create_quote`] quotes it. `price` is scaled by
    /// [`crate::types::SCALE_FACTOR`].
    pub async fn create_quote_naked(
        &self,
        request_id: RequestId,
        price: u64,
    ) -> Result<OfferQuoteResponse> {
        let body = CreateQuoteBody { request_id, price };

        self.request(Method::POST, "/rfq/quote/naked", Some(&body), true)
            .await
    }

    /// Cancel one of the user's open quotes, releasing its reservation.
    pub async fn cancel_quote(&self, offer_id: QuoteId) -> Result<()> {
        let body = serde_json::json!({ "offer_id": offer_id });

        self.request_empty(Method::DELETE, "/rfq/quote", Some(&body))
            .await
    }

    /// Atomically cancel one of the user's open quotes and quote its request
    /// anew. `price` is scaled by [`crate::types::SCALE_FACTOR`].
    pub async fn replace_quote(&self, offer_id: QuoteId, price: u64) -> Result<OfferQuoteResponse> {
        let body = serde_json::json!({ "offer_id": offer_id, "price": price });

        self.request(Method::POST, "/rfq/replace", Some(&body), true)
            .await
    }

    /// Accept a quote, matching the request.
    pub async fn accept_quote(&self, offer_id: QuoteId) -> Result<()> {
        let body = serde_json::json!({ "offer_id": offer_id });

        self.request_empty(Method::POST, "/rfq/accept", Some(&body))
            .await
    }

    /// Create a basket request: several tokens filled all or nothing. With
    /// [`RequestBasketBody::margin`] it trades into the margin account.
    pub async fn request_basket(&self, body: &RequestBasketBody) -> Result<RequestQuoteResponse> {
        self.request(Method::POST, "/rfq/basket/request", Some(body), true)
            .await
    }

    /// One page of the user's basket requests in any status, newest first.
    pub async fn get_basket_requests(
        &self,
        last_cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<UserBasketRequest>> {
        let mut query = QueryString::new("/rfq/basket/requests");
        query.push_page(last_cursor, limit);

        self.request(Method::GET, &query.path, None::<&()>, true)
            .await
    }

    /// Cancel one of the user's open basket requests.
    pub async fn cancel_basket(&self, request_id: RequestId) -> Result<()> {
        let body = serde_json::json!({ "request_id": request_id });

        self.request_empty(Method::POST, "/rfq/basket/cancel", Some(&body))
            .await
    }

    /// Get the open quotes for one of the user's basket requests.
    pub async fn get_basket_quotes(
        &self,
        request_id: RequestId,
    ) -> Result<GetBasketQuotesResponse> {
        let path = format!("/rfq/basket/quote?request_id={request_id}");

        self.request(Method::GET, &path, None::<&()>, true).await
    }

    /// Accept a basket quote. Every leg settles at once.
    pub async fn accept_basket(&self, quote_id: QuoteId) -> Result<AcceptBasketResponse> {
        let body = serde_json::json!({ "quote_id": quote_id });

        self.request(Method::POST, "/rfq/basket/accept", Some(&body), true)
            .await
    }

    /// Quote an open basket request with one price per leg, in the request's
    /// leg order. Prices are scaled by [`crate::types::SCALE_FACTOR`].
    pub async fn quote_basket(
        &self,
        request_id: RequestId,
        prices: &[u64],
    ) -> Result<OfferQuoteResponse> {
        let body = QuoteBasketBody { request_id, prices };

        self.request(Method::POST, "/rfq/basket/quote", Some(&body), true)
            .await
    }

    /// Quote an open basket request without holding the tokens its requester
    /// buys. They are split out of USDC if the quote is accepted, one split
    /// per market. Reserves the USDC the splits and the legs the quoter buys
    /// cost beyond what its sales pay. Prices are as in
    /// [`Client::quote_basket`].
    pub async fn quote_basket_naked(
        &self,
        request_id: RequestId,
        prices: &[u64],
    ) -> Result<OfferQuoteResponse> {
        let body = QuoteBasketBody { request_id, prices };

        self.request(Method::POST, "/rfq/basket/quote/naked", Some(&body), true)
            .await
    }

    // Margin

    /// The user's margin account: its holdings, advance and guaranteed
    /// payout. It opens the first time it is used.
    pub async fn get_margin_account(&self) -> Result<MarginAccount> {
        self.request(Method::GET, "/margin/get-account", None::<&()>, true)
            .await
    }

    /// Move tokens from the balance into the margin account. Requires the
    /// `trade` scope.
    pub async fn add_margin_tokens(&self, tokens: &[TokenHolding]) -> Result<CashResponse> {
        let body = HoldingsBody { tokens };

        self.request(Method::POST, "/margin/add-tokens", Some(&body), true)
            .await
    }

    /// Move tokens from the margin account back into the balance. Requires
    /// the `trade` scope.
    pub async fn remove_margin_tokens(&self, tokens: &[TokenHolding]) -> Result<CashResponse> {
        let body = HoldingsBody { tokens };

        self.request(Method::POST, "/margin/remove-tokens", Some(&body), true)
            .await
    }

    /// Move the advance to the current guaranteed payout. Requires the
    /// `trade` scope.
    pub async fn refresh_margin_account(&self) -> Result<CashResponse> {
        self.request(Method::POST, "/margin/refresh-account", None::<&()>, true)
            .await
    }

    /// The user's tokens in resolved markets, in the balance and the margin
    /// account, with what they pay.
    pub async fn get_resolved_positions(&self) -> Result<GetResolvedResponse> {
        self.request(Method::GET, "/margin/get-resolved", None::<&()>, true)
            .await
    }

    /// Redeem the balance's tokens of a resolved market for USDC. Tokens in
    /// the margin account redeem on their own. Requires the `trade` scope.
    pub async fn redeem_market(&self, condition_id: B256) -> Result<()> {
        let body = serde_json::json!({ "condition_id": condition_id });

        self.request_empty(Method::POST, "/margin/redeem-market", Some(&body))
            .await
    }

    /// The guaranteed payout of a set of tokens, up to 256. Nothing moves.
    pub async fn value_holdings(&self, tokens: &[TokenHolding]) -> Result<ValueHoldingsResponse> {
        let body = HoldingsBody { tokens };

        self.request(Method::POST, "/margin/value-holdings", Some(&body), true)
            .await
    }

    /// Pick, from up to 256 tokens, the basket with the most of its cost
    /// covered by margin.
    pub async fn suggest_basket(&self, tokens: &[BookIdentifier]) -> Result<SuggestBasketResponse> {
        let body = TokensBody { tokens };

        self.request(Method::POST, "/margin/suggest-basket", Some(&body), true)
            .await
    }

    /// For up to 32 tokens, each token's market and the markets related to
    /// it.
    pub async fn get_margin_markets(
        &self,
        tokens: &[BookIdentifier],
    ) -> Result<GetMarketsResponse> {
        let body = TokensBody { tokens };

        self.request(Method::POST, "/margin/get-markets", Some(&body), true)
            .await
    }

    // Websockets

    /// Connect the user event stream: quotes on the user's requests, RFQ
    /// and basket matches, and trade events. Mints a fresh ticket per call.
    #[cfg(feature = "ws")]
    pub async fn user_stream(&self) -> Result<crate::ws::EventStream> {
        let ws_url = self.ws_url.as_deref().ok_or(Error::MissingWsUrl)?;
        let ticket = self.ws_ticket().await?.ticket;

        crate::ws::connect_user(ws_url, &ticket).await
    }

    /// Subscribe to the RFQ streams of `markets`. Returns the open-request
    /// snapshot together with the live event stream. Mints a fresh ticket
    /// per call.
    #[cfg(feature = "ws")]
    pub async fn rfq_stream(
        &self,
        markets: &[BookIdentifier],
    ) -> Result<crate::ws::RfqSubscription> {
        let ws_url = self.ws_url.as_deref().ok_or(Error::MissingWsUrl)?;
        let ticket = self.ws_ticket().await?.ticket;

        crate::ws::connect_rfq(ws_url, &ticket, markets).await
    }

    /// Subscribe to every basket request. Returns the open-request snapshot
    /// together with the live event stream. Mints a fresh ticket per call.
    #[cfg(feature = "ws")]
    pub async fn basket_stream(&self) -> Result<crate::ws::BasketSubscription> {
        let ws_url = self.ws_url.as_deref().ok_or(Error::MissingWsUrl)?;
        let ticket = self.ws_ticket().await?.ticket;

        crate::ws::connect_basket(ws_url, &ticket).await
    }

    /// The user stream with automatic reconnection: when the connection
    /// drops, a fresh ticket is minted and the stream resumes after a short
    /// pause. Events sent while disconnected are not replayed.
    #[cfg(feature = "ws")]
    pub async fn user_stream_reconnecting(&self) -> Result<ReconnectingUserStream> {
        Ok(ReconnectingUserStream {
            inner: self.user_stream().await?,
            client: self.clone(),
        })
    }

    /// The whole taker flow in one call: request a quote, accept the first
    /// offer to arrive on the user stream, and return the match
    /// confirmation. Fails with [`Error::Timeout`] if no offer arrives and
    /// matches within `timeout`.
    #[cfg(feature = "ws")]
    pub async fn request_and_accept_first(
        &self,
        body: &RequestQuoteBody,
        timeout: Duration,
    ) -> Result<crate::ws::RfqMatch> {
        use crate::ws::WsEvent;

        // Connect before requesting so no offer can slip past.
        let mut stream = self.user_stream().await?;
        let request_id = self.request_quote(body).await?.request_id;

        let flow = async {
            let mut accepted = false;
            while let Some(event) = stream.next_event().await {
                match event? {
                    WsEvent::RfqOffer(quote) if quote.request_id == request_id && !accepted => {
                        self.accept_quote(quote.quote_id).await?;
                        accepted = true;
                    }
                    WsEvent::RfqMatch(rfq_match) if rfq_match.request_id == request_id => {
                        return Ok(rfq_match);
                    }
                    _ => {}
                }
            }

            Err(Error::StreamClosed)
        };

        tokio::time::timeout(timeout, flow)
            .await
            .map_err(|_| Error::Timeout)?
    }

    /// The whole basket flow in one call: request a basket, accept the first
    /// quote to arrive on the user stream, and return it with what accepting
    /// it moved. Fails with [`Error::Timeout`] if no quote arrives within
    /// `timeout`.
    #[cfg(feature = "ws")]
    pub async fn request_basket_and_accept_first(
        &self,
        body: &RequestBasketBody,
        timeout: Duration,
    ) -> Result<(BasketQuote, AcceptBasketResponse)> {
        use crate::ws::WsEvent;

        // Connect before requesting so no quote can slip past.
        let mut stream = self.user_stream().await?;
        let request_id = self.request_basket(body).await?.request_id;

        let flow = async {
            while let Some(event) = stream.next_event().await {
                if let WsEvent::BasketQuote(quote) = event?
                    && quote.request_id == request_id
                {
                    let accepted = self.accept_basket(quote.quote_id).await?;

                    return Ok((quote, accepted));
                }
            }

            Err(Error::StreamClosed)
        };

        tokio::time::timeout(timeout, flow)
            .await
            .map_err(|_| Error::Timeout)?
    }

    // Plumbing

    async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path_and_query: &str,
        body: Option<&impl Serialize>,
        authed: bool,
    ) -> Result<T> {
        let response = self.send(method, path_and_query, body, authed).await?;
        let bytes = response.bytes().await.map_err(Error::Transport)?;

        serde_json::from_slice(&bytes).map_err(Error::Decode)
    }

    async fn request_empty(
        &self,
        method: Method,
        path_and_query: &str,
        body: Option<&impl Serialize>,
    ) -> Result<()> {
        self.send(method, path_and_query, body, true).await?;

        Ok(())
    }

    async fn send(
        &self,
        method: Method,
        path_and_query: &str,
        body: Option<&impl Serialize>,
        authed: bool,
    ) -> Result<reqwest::Response> {
        let body_bytes = match body {
            Some(body) => serde_json::to_vec(body).map_err(Error::Encode)?,
            None => Vec::new(),
        };

        let url = format!("{}{}", self.base_url, path_and_query);
        let mut request = self.http.request(method.clone(), url);

        if authed {
            request = match &self.credential {
                Some(Credential::Session { token }) => {
                    request.header(AUTHORIZATION, format!("Bearer {token}"))
                }
                Some(Credential::ApiKey { key_id, secret }) => {
                    let timestamp_ms = now_ms()?;
                    let message = crate::sign::canonical_message(
                        timestamp_ms,
                        method.as_str(),
                        path_and_query,
                        &body_bytes,
                    );

                    request
                        .header("APIKEY", key_id)
                        .header("X-Hmac-Timestamp", timestamp_ms.to_string())
                        .header("X-Hmac-Signature", crate::sign::sign(secret, &message))
                }
                None => return Err(Error::MissingCredential),
            };
        }

        // The signature covers `body_bytes` exactly, so those bytes are what
        // must go on the wire.
        if body.is_some() {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .body(body_bytes);
        }

        let response = request.send().await.map_err(Error::Transport)?;
        let status = response.status();

        if status.is_success() {
            return Ok(response);
        }

        let message = match response.text().await {
            Ok(text) => match serde_json::from_str::<ErrorResponse>(&text) {
                Ok(parsed) => parsed.error,
                Err(_) if !text.trim().is_empty() => text,
                Err(_) => status.canonical_reason().unwrap_or("unknown").to_owned(),
            },
            Err(_) => status.canonical_reason().unwrap_or("unknown").to_owned(),
        };

        Err(Error::Api {
            status: status.as_u16(),
            message,
        })
    }
}

/// [`Client::user_stream`] wrapped with reconnection: connection drops are
/// healed by minting a fresh ticket, while errors reconnecting cannot fix (a
/// revoked credential, an undecodable frame) are returned.
#[cfg(feature = "ws")]
#[derive(Debug)]
pub struct ReconnectingUserStream {
    client: Client,
    inner: crate::ws::EventStream,
}

#[cfg(feature = "ws")]
impl ReconnectingUserStream {
    const RECONNECT_PAUSE: Duration = Duration::from_secs(1);

    /// The next event; reconnects instead of ending when the connection
    /// closes or fails.
    pub async fn next_event(&mut self) -> Result<crate::ws::WsEvent> {
        loop {
            match self.inner.next_event().await {
                Some(Ok(event)) => return Ok(event),
                Some(Err(Error::Ws(_))) | None => {
                    tokio::time::sleep(Self::RECONNECT_PAUSE).await;
                    self.inner = self.client.user_stream().await?;
                }
                Some(Err(error)) => return Err(error),
            }
        }
    }
}

/// A path with a growing query string. Values are percent-encoded, so the
/// string signed is the string sent: a raw `+`, as in an RFC 3339 offset,
/// would reach the server as a space.
struct QueryString {
    path: String,
    sep: char,
}

impl QueryString {
    fn new(path: &str) -> Self {
        QueryString {
            path: path.to_owned(),
            sep: '?',
        }
    }

    fn push(&mut self, key: &str, value: &str) {
        self.path.push(self.sep);
        self.path.push_str(key);
        self.path.push('=');

        for byte in value.bytes() {
            let unreserved =
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');

            if unreserved {
                self.path.push(char::from(byte));
            } else {
                self.path.push_str(&format!("%{byte:02X}"));
            }
        }

        self.sep = '&';
    }

    fn push_market(&mut self, venue: Option<Venue>, asset_id: Option<AssetId>) {
        if let Some(venue) = venue {
            self.push("venue_id", venue.as_str());
        }
        if let Some(asset_id) = asset_id {
            self.push("asset_id", &asset_id.to_string());
        }
    }

    fn push_page(&mut self, last_cursor: Option<&str>, limit: Option<u32>) {
        if let Some(last_cursor) = last_cursor {
            self.push("last_cursor", last_cursor);
        }
        if let Some(limit) = limit {
            self.push("limit", &limit.to_string());
        }
    }
}

/// The string a unit enum variant serializes to.
fn wire_name(value: &impl Serialize) -> Result<String> {
    match serde_json::to_value(value).map_err(Error::Encode)? {
        serde_json::Value::String(name) => Ok(name),
        other => Ok(other.to_string()),
    }
}

fn env_var(name: &'static str) -> Result<String> {
    std::env::var(name).map_err(|_| Error::MissingEnv(name))
}

fn now_ms() -> Result<i64> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Clock)?;

    Ok(elapsed.as_millis() as i64)
}

fn trim_trailing_slash(mut url: String) -> String {
    while url.ends_with('/') {
        url.pop();
    }

    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_debug_is_redacted() {
        let session = format!("{:?}", Credential::session("super-secret-token"));
        assert!(!session.contains("super-secret-token"));

        let api_key = format!("{:?}", Credential::api_key("key-id", "super-secret"));
        assert!(api_key.contains("key-id"));
        assert!(!api_key.contains("super-secret"));
    }

    #[test]
    fn query_values_are_percent_encoded() {
        let mut query = QueryString::new("/custody/get-ledger");
        query.push("from", "2026-12-02T10:00:00.5+00:00");
        query.push("asset_ids", "0xab,0xcd");
        query.push("limit", "100");

        assert_eq!(
            query.path,
            "/custody/get-ledger?from=2026-12-02T10%3A00%3A00.5%2B00%3A00&asset_ids=0xab%2C0xcd&limit=100"
        );

        // The URL parser leaves the encoded query alone, so what is signed
        // is what goes on the wire.
        let url = reqwest::Url::parse(&format!("https://api.example.com{}", query.path)).unwrap();
        assert_eq!(
            format!("{}?{}", url.path(), url.query().unwrap()),
            query.path
        );
    }

    #[test]
    fn builder_rejects_non_http_urls() {
        assert!(matches!(
            Client::builder("ftp://example.com").build(),
            Err(Error::InvalidUrl(_))
        ));
    }

    #[test]
    fn builder_trims_trailing_slashes() {
        let client = Client::builder("https://api.example.com/").build().unwrap();
        assert_eq!(client.base_url(), "https://api.example.com");
    }
}
