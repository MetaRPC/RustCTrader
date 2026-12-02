//! Reads the account and one price. Sends no orders. Run: cargo run --example quickstart

mod common;

use metarpc_ctrader::{to_decimal, CTraderAccount, CTraderService, Decimal};

fn show(value: Option<Decimal>) -> String {
    value.map_or("not available".to_string(), |v| v.to_string())
}

pub async fn run(account: &CTraderAccount) -> common::Result<()> {
    let summary = account.account_summary().await?;
    let balance = show(to_decimal(&summary.balance)?);
    let equity = show(to_decimal(&summary.equity)?);
    println!("balance {balance} {}, equity {equity}", summary.currency);
    let service = CTraderService::new(account.clone());
    let quote = service.quote("EURUSD").await?;
    println!("EURUSD {} / {}", show(quote.bid), show(quote.ask));
    Ok(())
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    common::start(run).await
}
