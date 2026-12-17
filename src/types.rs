//! Wire types for the Symbiosis API.
//!
//! Token amounts are [`U256`] and serialize as 0x-prefixed hex strings.
//! Prices are integers scaled by [`SCALE_FACTOR`]. Fee rates are basis
//! points over [`BPS_SCALE`].

use std::fmt::{self, Display, Formatter};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use alloy_primitives::{Address, B256, U256};

/// Prices and token amounts are fixed-point with six decimals.
pub const SCALE_FACTOR: u64 = 1_000_000;

/// The denominator for fee rates expressed in basis points.
pub const BPS_SCALE: u64 = 10_000;

/// Whole USDC as a scaled on-wire amount.
pub fn usdc(amount: u64) -> U256 {
    U256::from(amount) * U256::from(SCALE_FACTOR)
}

/// Whole outcome shares as a scaled on-wire amount.
pub fn shares(count: u64) -> U256 {
    U256::from(count) * U256::from(SCALE_FACTOR)
}

/// A price in cents as the scaled integer the quote endpoints expect.
pub const fn price_cents(cents: u64) -> u64 {
    cents * SCALE_FACTOR / 100
}

/// An API key scope, named in [`CreateApiKeyRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Read,
    Trade,
    Withdraw,
}

macro_rules! uuid_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl Display for $name {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl From<Uuid> for $name {
            fn from(uuid: Uuid) -> Self {
                Self(uuid)
            }
        }
    };
}

uuid_id!(
    /// A user account id.
    UserId
);
uuid_id!(
    /// An RFQ quote request id.
    RequestId
);
uuid_id!(
    /// An RFQ quote id.
    QuoteId
);
uuid_id!(
    /// An RFQ match id.
    MatchId
);

/// A market's asset id, a 32-byte value rendered as a 0x-prefixed hex string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AssetId(pub B256);

impl Display for AssetId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

impl From<B256> for AssetId {
    fn from(b256: B256) -> Self {
        Self(b256)
    }
}

impl std::str::FromStr for AssetId {
    type Err = <B256 as std::str::FromStr>::Err;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(Self)
    }
}

/// The supported markets of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Venue {
    Polymarket,
    Kalshi,
    Limitless,
}

impl Venue {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Venue::Polymarket => "polymarket",
            Venue::Kalshi => "kalshi",
            Venue::Limitless => "limitless",
        }
    }
}

impl Display for Venue {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Chain {
    Polygon,
    Solana,
    Base,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Bid,
    Ask,
}

impl Side {
    pub const fn opposite(&self) -> Self {
        match self {
            Side::Bid => Side::Ask,
            Side::Ask => Side::Bid,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuoteStatus {
    Open,
    Matched,
    Expired,
    Cancelled,
}

// Auth

/// The account and credential behind a request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WhoamiResponse {
    pub user_id: UserId,
    pub scopes: Vec<String>,
    /// The API key that signed the request; `None` for a session.
    pub api_key_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignupRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignupResponse {
    pub user_id: UserId,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoginResponse {
    pub token: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateApiKeyRequest {
    pub label: String,
    /// Password sessions cannot mint keys with [`Scope::Withdraw`].
    pub scopes: Vec<Scope>,
    pub expires_in_secs: Option<u64>,
}

/// The only response that ever carries the raw secret.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateApiKeyResponse {
    pub api_key_id: String,
    pub secret: String,
    pub label: String,
    pub scopes: Vec<String>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiKeySummary {
    pub api_key_id: String,
    pub label: String,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuditEvent {
    pub id: Uuid,
    pub user_id: UserId,
    pub event_type: String,
    pub created_at: DateTime<Utc>,
    pub api_key_id: Option<String>,
    pub ip_address: Option<String>,
}

/// A short-lived websocket ticket, passed as the `ticket` query parameter on
/// the upgrade request.
#[derive(Debug, Clone, Deserialize)]
pub struct WsTicketResponse {
    pub ticket: String,
}

// Custody

#[derive(Debug, Clone, Serialize)]
pub struct CreateDepositAddressRequest {
    pub chain: Chain,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DepositAddress {
    pub chain: Chain,
    /// In the chain's own text form: EIP-55 checksummed hex on EVM chains,
    /// base58 on Solana.
    pub address: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DepositAddressRecord {
    pub chain: Chain,
    /// In the chain's own text form: EIP-55 checksummed hex on EVM chains,
    /// base58 on Solana.
    pub address: String,
    pub nonce: i64,
    pub current: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GetDepositAddressesResponse {
    pub addresses: Vec<DepositAddressRecord>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BalanceResponse {
    pub asset_id: AssetId,
    pub balance: U256,
    pub pending_balance: U256,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UsdcBalanceResponse {
    pub balance: U256,
    pub pending_balance: U256,
}

/// One market balance from the paginated `get-balances` listing.
#[derive(Debug, Clone, Deserialize)]
pub struct VenueBalance {
    pub venue: Venue,
    pub asset_id: AssetId,
    pub balance: U256,
    pub pending_balance: U256,
}

/// One page of a list endpoint. A non-empty page always carries a
/// `next_cursor`; the end of the list is an empty page.
#[derive(Debug, Clone, Deserialize)]
pub struct Page<T> {
    pub next_cursor: Option<String>,
    pub items: Vec<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerAccount {
    Available,
    Pending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerDirection {
    Credit,
    Debit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerReason {
    Deposit,
    Withdrawal,
    ReserveRfq,
    ReserveTrade,
    Release,
    Trade,
    Fee,
    Margin,
    Redemption,
    Split,
    Merge,
}

/// One row of the append-only balance journal, newest first.
#[derive(Debug, Clone, Deserialize)]
pub struct LedgerEntry {
    /// Unique and strictly increasing.
    pub entry_id: i64,
    /// `None` (with `asset_id`) for entries against the USDC balance.
    pub venue: Option<Venue>,
    pub asset_id: Option<AssetId>,
    pub account: LedgerAccount,
    /// Signed delta in native token units, as a decimal string.
    pub delta: String,
    pub reason: LedgerReason,
    /// The order, quote, match, or withdrawal id behind the movement, or the
    /// deposit transaction id.
    pub ref_id: String,
    pub created_at: DateTime<Utc>,
}

/// Filters for [`crate::Client::get_ledger`]. Every field is optional.
#[derive(Debug, Clone, Default)]
pub struct LedgerQuery {
    /// `true` keeps only USDC entries; `false` keeps only market-asset entries.
    pub usdc: Option<bool>,
    pub asset_id: Option<AssetId>,
    pub account: Option<LedgerAccount>,
    pub direction: Option<LedgerDirection>,
    /// Only entries with one of these reasons. Empty keeps every reason.
    pub reasons: Vec<LedgerReason>,
    /// Minimum absolute delta, in native token units.
    pub min_amount: Option<U256>,
    /// Maximum absolute delta, in native token units.
    pub max_amount: Option<U256>,
    /// Only entries at or after this instant.
    pub from: Option<DateTime<Utc>>,
    /// Only entries at or before this instant.
    pub to: Option<DateTime<Utc>>,
    pub last_cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "withdraw_asset_type", rename_all = "snake_case")]
pub enum WithdrawAsset {
    Asset {
        venue: Venue,
        asset_id: AssetId,
    },
    #[serde(rename = "usdc")]
    Usdc {
        chain: Chain,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct WithdrawRequest {
    pub recipient: Address,
    pub asset: WithdrawAsset,
    pub amount: U256,
    pub client_withdrawal_id: Uuid,
}

/// Where a withdrawal stands. A new market-asset withdrawal starts `Queued`
/// and a new USDC withdrawal `AwaitingFunding`. Replaying a
/// `client_withdrawal_id` reports the original withdrawal's current status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum WithdrawStatus {
    Queued,
    Pending,
    Confirmed,
    Failed,
    AwaitingFunding,
    PendingPayout,
    Completed,
    NeedsReview,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WithdrawResponse {
    /// Globally unique. A replayed `client_withdrawal_id` returns the
    /// original id.
    pub withdrawal_id: Uuid,
    pub status: WithdrawStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WithdrawalTransactionStatus {
    Waiting,
    Accepted,
    Reverted,
    Failed,
}

/// One onchain transaction of a withdrawal.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WithdrawalTransaction {
    /// Globally unique; the stable key for this transaction.
    pub job_id: Uuid,
    pub status: WithdrawalTransactionStatus,
    /// Present once broadcast. Can change if the job is re-signed.
    pub transaction_hash: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// One of the user's withdrawals.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WithdrawalRecord {
    pub withdrawal_id: Uuid,
    pub amount: U256,
    /// `None` for USDC withdrawals.
    pub asset_id: Option<AssetId>,
    pub chain: Chain,
    pub status: WithdrawStatus,
    pub transactions: Vec<WithdrawalTransaction>,
    pub created_at: DateTime<Utc>,
}

/// A split of USDC into a market's two outcome tokens, or a merge of the two
/// back into USDC.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ConversionRequest {
    pub venue: Venue,
    pub condition_id: B256,
    /// USDC to split, or the amount of each outcome token to merge. One USDC
    /// is one of each token.
    pub amount: U256,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct ConversionResponse {
    /// Globally unique. The ledger entries of the conversion reference it.
    pub conversion_id: Uuid,
}

// RFQ

#[derive(Debug, Clone, Serialize)]
pub struct RequestQuoteBody {
    pub asset_id: AssetId,
    pub venue_id: Venue,
    pub amount: U256,
    pub side: Side,
    pub disclose_identity: bool,
}

impl RequestQuoteBody {
    /// A quote request with identity disclosure off.
    pub fn new(venue: Venue, asset_id: AssetId, side: Side, amount: U256) -> Self {
        Self {
            asset_id,
            venue_id: venue,
            amount,
            side,
            disclose_identity: false,
        }
    }

    /// Disclose the requester's identity to quoters.
    pub fn disclose_identity(mut self) -> Self {
        self.disclose_identity = true;
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RequestQuoteResponse {
    pub request_id: RequestId,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateQuoteBody {
    pub request_id: RequestId,
    /// Scaled by [`SCALE_FACTOR`].
    pub price: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OfferQuoteResponse {
    pub request_id: RequestId,
    pub offer_id: QuoteId,
}

/// A quote request as disclosed to the market. `user_id` is present only when
/// the requester opted into disclosure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicQuoteRequest {
    pub request_id: RequestId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<UserId>,
    pub asset_id: AssetId,
    pub venue_id: Venue,
    pub amount: U256,
    pub side: Side,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    pub request_id: RequestId,
    pub quoter_id: UserId,
    pub requester_id: UserId,
    pub quote_id: QuoteId,
    /// Scaled by [`SCALE_FACTOR`].
    pub price: u64,
    pub status: QuoteStatus,
    /// The taker fee rate pinned when the quote was created, paid by the
    /// requester on the USDC leg at settlement.
    pub fee_bps: u16,
    pub expires_at: DateTime<Utc>,
}

/// One of the user's own quotes. Omits the requester's identity: that is
/// disclosed only on a match.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UserQuote {
    pub quote_id: QuoteId,
    pub request_id: RequestId,
    /// Scaled by [`SCALE_FACTOR`].
    pub price: u64,
    pub status: QuoteStatus,
    pub fee_bps: u16,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GetQuotesByRequestResponse {
    pub quotes: Vec<UserQuote>,
}

/// A settled match as returned to either counterparty, with the economic
/// terms the slimmer websocket event does not carry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UserRfqMatch {
    pub match_id: MatchId,
    pub request_id: RequestId,
    pub quote_id: QuoteId,
    pub requester_id: UserId,
    pub quoter_id: UserId,
    pub venue_id: Venue,
    pub asset_id: AssetId,
    /// The side of the request; the quoter took the opposite.
    pub side: Side,
    /// Scaled by [`SCALE_FACTOR`].
    pub price: u64,
    pub amount: U256,
    /// The taker fee rate pinned on the matched quote, paid by the requester.
    pub fee_bps: u16,
    /// The taker fee charged to the requester, in USDC.
    pub fee_amount: U256,
    pub created_at: DateTime<Utc>,
}

/// One token of a basket. `side` is the requester's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasketLeg {
    pub venue_id: Venue,
    pub asset_id: AssetId,
    pub amount: U256,
    pub side: Side,
}

impl BasketLeg {
    pub fn new(venue: Venue, asset_id: AssetId, side: Side, amount: U256) -> Self {
        Self {
            venue_id: venue,
            asset_id,
            amount,
            side,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RequestBasketBody {
    /// Whether the basket trades into the margin account. Otherwise it
    /// trades against balances.
    pub margin: bool,
    /// 1 to 32 legs, each a different token.
    pub legs: Vec<BasketLeg>,
}

impl RequestBasketBody {
    /// A basket request that trades against balances.
    pub fn new(legs: Vec<BasketLeg>) -> Self {
        Self {
            margin: false,
            legs,
        }
    }

    /// Trade into the margin account.
    pub fn margin(mut self) -> Self {
        self.margin = true;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum QuoteRequestStatus {
    Open,
    Matched,
    Cancelled,
}

/// One of the user's basket requests.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UserBasketRequest {
    pub request_id: RequestId,
    /// Whether it trades into the margin account.
    pub margin: bool,
    /// Sorted by token.
    pub legs: Vec<BasketLeg>,
    pub status: QuoteRequestStatus,
    pub created_at: DateTime<Utc>,
    /// An open request takes no quotes after this.
    pub expires_at: DateTime<Utc>,
    /// Quotes received, in any status.
    pub quotes: u64,
    pub first_quote_at: Option<DateTime<Utc>>,
    pub last_quote_at: Option<DateTime<Utc>>,
    /// The newest quote's prices, one per leg. Scaled by [`SCALE_FACTOR`].
    pub last_prices: Option<Vec<u64>>,
    /// The accepted quote. Present once matched.
    pub fill: Option<BasketFill>,
}

/// The accepted quote on a basket request and what it moved.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BasketFill {
    pub quote_id: QuoteId,
    /// One per leg, in the request's leg order. Scaled by [`SCALE_FACTOR`].
    pub prices: Vec<u64>,
    /// The taker fee the requester was charged.
    pub fee: U256,
    /// USDC the requester paid, fee included. At most one of `paid` and
    /// `received` is non-zero.
    pub paid: U256,
    /// USDC the requester received, after the fee.
    pub received: U256,
    pub filled_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GetBasketQuotesResponse {
    pub quotes: Vec<BasketQuote>,
}

/// USDC between the requester's balance and the basket. At most one of
/// `paid` and `received` is non-zero, and both have the fee taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct AcceptBasketResponse {
    pub paid: U256,
    pub received: U256,
    /// The taker fee charged to the requester.
    pub fee: U256,
}

/// A basket request as disclosed to quoters: several tokens filled all or
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasketRequest {
    pub request_id: RequestId,
    /// Sorted by token.
    pub legs: Vec<BasketLeg>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuoteBasketBody<'a> {
    pub request_id: RequestId,
    /// One per leg, in the request's leg order. Scaled by [`SCALE_FACTOR`].
    pub prices: &'a [u64],
}

/// A price for every leg of a basket request, sent to the requester.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BasketQuote {
    pub quote_id: QuoteId,
    pub request_id: RequestId,
    pub requester_id: UserId,
    /// One per leg, in the request's leg order. Scaled by [`SCALE_FACTOR`].
    pub prices: Vec<u64>,
    /// The margin account's advance once the quote is accepted. Zero for a
    /// basket outside it.
    pub advance: U256,
    /// The taker fee rate, fixed when the quote was created. Only the
    /// requester pays it.
    pub fee_bps: u16,
    /// The taker fee in USDC, charged on the basket's net USDC.
    pub fee: U256,
    /// USDC the requester pays on accept, fee included. At most one of
    /// `paid` and `received` is non-zero.
    pub paid: U256,
    /// USDC the requester receives on accept, after the fee.
    pub received: U256,
    pub expires_at: DateTime<Utc>,
}

/// An accepted basket quote, sent to both sides.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BasketMatch {
    pub quote_id: QuoteId,
    pub request_id: RequestId,
    pub requester_id: UserId,
    pub quoter_id: UserId,
    pub legs: Vec<BasketLeg>,
    /// One per leg. Scaled by [`SCALE_FACTOR`].
    pub prices: Vec<u64>,
    /// The taker fee rate of the accepted quote.
    pub fee_bps: u16,
}

/// A venue and asset pair identifying a single market.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BookIdentifier {
    pub venue: Venue,
    pub asset_id: AssetId,
}

// Margin

/// An amount of one outcome token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenHolding {
    pub venue: Venue,
    pub asset_id: AssetId,
    pub amount: U256,
}

impl TokenHolding {
    pub fn new(venue: Venue, asset_id: AssetId, amount: U256) -> Self {
        Self {
            venue,
            asset_id,
            amount,
        }
    }
}

/// The user's margin account.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MarginAccount {
    /// USDC margin is covering against the holdings.
    pub advance: U256,
    /// The least the holdings pay in any outcome. A refresh moves the
    /// advance to it.
    pub guaranteed_payout: U256,
    pub holdings: Vec<TokenHolding>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HoldingsBody<'a> {
    pub tokens: &'a [TokenHolding],
}

/// USDC between the user's balance and their margin account. At most one of
/// `paid` and `received` is non-zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct CashResponse {
    pub paid: U256,
    pub received: U256,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GetResolvedResponse {
    /// Newest resolution first.
    pub positions: Vec<ResolvedPosition>,
}

/// A resolved market's tokens in the balance or the margin account.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResolvedPosition {
    pub venue: Venue,
    pub condition_id: B256,
    pub yes_asset_id: AssetId,
    pub no_asset_id: AssetId,
    /// In the margin account. Otherwise in the balance.
    pub margin: bool,
    pub yes: U256,
    pub no: U256,
    /// USDC the tokens pay.
    pub payout: U256,
    /// Whether redemption has been asked for. The payout arrives once it
    /// settles on-chain.
    pub redeeming: bool,
    pub resolved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ValueHoldingsResponse {
    /// The least the holdings pay in any outcome: the advance they would
    /// earn.
    pub guaranteed_payout: U256,
    /// The version of the model that priced them, if it has one.
    pub oracle_version: Option<B256>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokensBody<'a> {
    pub tokens: &'a [BookIdentifier],
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SuggestBasketResponse {
    /// At most four of the tokens, on different markets, in pairs. One token
    /// of each pair pays in every outcome. Empty when the tokens hold no
    /// such pair.
    pub tokens: Vec<BookIdentifier>,
    /// What margin covers of one share of each token.
    pub covered: U256,
    /// What one share of each token costs at Polymarket's asks.
    pub cost: U256,
    /// The version of the model that answered, if it has one.
    pub oracle_version: Option<B256>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GetMarketsResponse {
    /// One per requested token, in request order.
    pub markets: Vec<TokenMarket>,
    /// The version of the model that answered, if it has one.
    pub oracle_version: Option<B256>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TokenMarket {
    pub venue: Venue,
    pub asset_id: AssetId,
    /// `None` when margin does not price the token, which then earns no
    /// advance.
    pub coverage: Option<Coverage>,
}

/// A token's market and the markets related to it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Coverage {
    /// Whether the token pays when its market is YES.
    pub yes: bool,
    pub market: Market,
    /// Markets that are YES whenever this one is.
    pub implies: Vec<Market>,
    /// Markets that make this one YES when they are.
    pub implied_by: Vec<Market>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Market {
    pub venue: Venue,
    pub condition_id: B256,
    pub status: MarketStatus,
    pub yes_asset_id: Option<AssetId>,
    pub no_asset_id: Option<AssetId>,
}

/// A market's outcome, resolved or forced by another market's resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MarketStatus {
    Open,
    Yes,
    No,
    /// The YES token pays `numerator / denominator` of a dollar.
    Split {
        numerator: u64,
        denominator: u64,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ErrorResponse {
    pub error: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn venue_serializes_snake_case() {
        assert_eq!(
            serde_json::to_string(&Venue::Polymarket).unwrap(),
            "\"polymarket\""
        );
        assert_eq!(serde_json::to_string(&Chain::Base).unwrap(), "\"Base\"");
        assert_eq!(serde_json::to_string(&Side::Bid).unwrap(), "\"Bid\"");
    }

    #[test]
    fn withdraw_asset_tag_matches_wire_format() {
        let usdc = WithdrawAsset::Usdc {
            chain: Chain::Polygon,
        };
        assert_eq!(
            serde_json::to_string(&usdc).unwrap(),
            r#"{"withdraw_asset_type":"usdc","chain":"Polygon"}"#
        );

        let asset = WithdrawAsset::Asset {
            venue: Venue::Kalshi,
            asset_id: AssetId(B256::repeat_byte(1)),
        };
        let json = serde_json::to_value(asset).unwrap();
        assert_eq!(json["withdraw_asset_type"], "asset");
        assert_eq!(json["venue"], "kalshi");
    }

    #[test]
    fn scope_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&Scope::Withdraw).unwrap(),
            "\"withdraw\""
        );
    }

    #[test]
    fn scaling_helpers_use_six_decimals() {
        assert_eq!(usdc(25), U256::from(25_000_000u64));
        assert_eq!(shares(100), U256::from(100_000_000u64));
        assert_eq!(price_cents(50), 500_000);
    }

    #[test]
    fn asset_id_parses_from_hex() {
        let id: AssetId = "0x0101010101010101010101010101010101010101010101010101010101010101"
            .parse()
            .unwrap();
        assert_eq!(id, AssetId(B256::repeat_byte(1)));
    }

    #[test]
    fn u256_round_trips_as_hex() {
        let response: UsdcBalanceResponse =
            serde_json::from_str(r#"{"balance":"0xf4240","pending_balance":"0x0"}"#).unwrap();
        assert_eq!(response.balance, U256::from(1_000_000u64));
        assert_eq!(response.pending_balance, U256::ZERO);
    }

    #[test]
    fn public_quote_request_parses_without_user_id() {
        let json = r#"{
            "request_id": "b4b9ad60-90b1-4b3e-8a0a-52960e11e46a",
            "asset_id": "0x0101010101010101010101010101010101010101010101010101010101010101",
            "venue_id": "polymarket",
            "amount": "0x64",
            "side": "Ask"
        }"#;

        let request: PublicQuoteRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.user_id, None);
        assert_eq!(request.amount, U256::from(100u64));
    }

    #[test]
    fn deposit_addresses_decode_in_each_chain_text_form() {
        let response: GetDepositAddressesResponse = serde_json::from_str(
            r#"{"addresses":[
                {"chain":"Polygon","address":"0x52908400098527886E0F7030069857D2E4169EE7","nonce":1,"current":true,"created_at":"2026-08-25T12:00:00Z"},
                {"chain":"Solana","address":"4Nd1mBQtrMJVYVfKf2PJy9NZUZdTAsp7D4xWLs4gDB4T","nonce":0,"current":true,"created_at":"2026-08-25T12:00:00Z"}
            ]}"#,
        )
        .unwrap();

        assert_eq!(
            response.addresses[0].address,
            "0x52908400098527886E0F7030069857D2E4169EE7"
        );
        assert_eq!(
            response.addresses[1].address,
            "4Nd1mBQtrMJVYVfKf2PJy9NZUZdTAsp7D4xWLs4gDB4T"
        );

        let created: DepositAddress = serde_json::from_str(
            r#"{"chain":"Base","address":"0x52908400098527886E0F7030069857D2E4169EE7"}"#,
        )
        .unwrap();

        assert_eq!(created.chain, Chain::Base);
    }

    #[test]
    fn withdraw_responses_decode_for_both_asset_kinds() {
        let asset: WithdrawResponse = serde_json::from_str(
            r#"{"withdrawal_id":"6f1c2f0e-7a53-4b7f-9d0e-3f1f5a2b9c11","status":"Queued"}"#,
        )
        .unwrap();

        assert_eq!(asset.status, WithdrawStatus::Queued);

        let usdc: WithdrawResponse = serde_json::from_str(
            r#"{"withdrawal_id":"6f1c2f0e-7a53-4b7f-9d0e-3f1f5a2b9c11","status":"AwaitingFunding"}"#,
        )
        .unwrap();

        assert_eq!(usdc.status, WithdrawStatus::AwaitingFunding);
    }
}
