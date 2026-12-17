//! Rust client for the Symbiosis REST and websocket APIs.
//!
//! The [`Client`] covers the full REST surface: accounts, API keys, custody,
//! RFQ and basket trading, and the margin account. With the `ws` feature (on
//! by default) it also connects the user, RFQ and basket event streams.
//!
//! # Authentication
//!
//! Two credentials are supported:
//!
//! - [`Credential::session`]: a bearer token from [`Client::login`].
//! - [`Credential::api_key`]: an HMAC key pair from [`Client::create_api_key`].
//!   Every request is signed with HMAC-SHA256 over
//!   `timestamp_ms "\n" METHOD "\n" PATH_AND_QUERY "\n" BODY`.
//!
//! # Example
//!
//! ```no_run
//! use symbiosis_sdk::Client;
//!
//! # async fn run() -> Result<(), symbiosis_sdk::Error> {
//! // Production endpoints; the API key comes from SYMBIOSIS_API_KEY_ID and
//! // SYMBIOSIS_API_KEY_SECRET.
//! let client = Client::from_env()?;
//!
//! let balance = client.get_usdc_balance().await?;
//! println!("balance: {}", balance.balance);
//! # Ok(())
//! # }
//! ```

mod client;
mod error;
pub mod sign;
pub mod types;

#[cfg(feature = "ws")]
mod reconnect;
#[cfg(feature = "ws")]
pub mod ws;

pub use client::{Client, ClientBuilder, Credential, PRODUCTION_URL, PRODUCTION_WS_URL};
pub use error::Error;
#[cfg(feature = "ws")]
pub use reconnect::{
    ReconnectingBasketSubscription, ReconnectingRfqSubscription, ReconnectingUserStream,
    UserStreamItem,
};

pub type Result<T, E = Error> = std::result::Result<T, E>;
