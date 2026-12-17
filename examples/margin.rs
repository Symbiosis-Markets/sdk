//! Trade a basket into the margin account: check what margin covers, fill
//! the basket in one call, and read the account back.
//!
//! ```sh
//! SYMBIOSIS_API_KEY_ID=... SYMBIOSIS_API_KEY_SECRET=... cargo run --example margin
//! ```

use std::time::Duration;

use symbiosis_sdk::Client;
use symbiosis_sdk::types::{
    AssetId, B256, BasketLeg, RequestBasketBody, Side, TokenHolding, Venue, shares,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::from_env()?;

    let no_on_a = AssetId(B256::repeat_byte(1));
    let yes_on_b = AssetId(B256::repeat_byte(2));

    // Nothing moves: this is what margin would cover.
    let value = client
        .value_holdings(&[
            TokenHolding::new(Venue::Polymarket, no_on_a, shares(80)),
            TokenHolding::new(Venue::Polymarket, yes_on_b, shares(60)),
        ])
        .await?;
    println!("guaranteed payout: {}", value.guaranteed_payout);

    let body = RequestBasketBody::new(vec![
        BasketLeg::new(Venue::Polymarket, no_on_a, Side::Bid, shares(80)),
        BasketLeg::new(Venue::Polymarket, yes_on_b, Side::Bid, shares(60)),
    ])
    .margin();
    let (quote, accepted) = client
        .request_basket_and_accept_first(&body, Duration::from_secs(30))
        .await?;
    println!(
        "paid {} with {} covered by margin (fee {})",
        accepted.paid, quote.advance, accepted.fee
    );

    let account = client.get_margin_account().await?;
    println!(
        "advance {} against {} holdings",
        account.advance,
        account.holdings.len()
    );

    Ok(())
}
