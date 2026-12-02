//! Reads the account and one price. Sends no orders. Run: cargo run --example quickstart

pub mod common;

use common::{say, Stop};
use metarpc_ctrader::{to_decimal, CTraderAccount, CTraderService, Decimal};

fn show(value: Option<Decimal>) -> String {
    value.map_or("not available".to_string(), |v| v.to_string())
}

async fn read(account: &CTraderAccount) -> common::Result<()> {
    let summary = account.account_summary().await?;
    let balance = show(to_decimal(&summary.balance)?);
    let equity = show(to_decimal(&summary.equity)?);
    say(format!(
        "balance {balance} {}, equity {equity}",
        summary.currency
    ));
    let service = CTraderService::new(account.clone());
    let quote = service.quote("EURUSD").await?;
    say(format!("EURUSD {} / {}", show(quote.bid), show(quote.ask)));
    Ok(())
}

pub async fn run(account: &CTraderAccount, stop: &Stop) -> common::Result<()> {
    match stop.or(read(account)).await {
        Some(result) => result,
        None => Err("Stopped.".into()),
    }
}

#[tokio::main]
async fn main() {
    common::start(run).await;
}
