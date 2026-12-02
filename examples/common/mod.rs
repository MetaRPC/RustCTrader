//! Shared by the examples: signs in, lets you choose a DEMO account, connects it, runs one example, disconnects.
//!
//! An open connection is billed until it is disconnected, so this disconnects also after an error.
//!
//! Settings come from environment variables:
//!   MRPC_API_KEY              your key from https://mrpc.pro/my (without it the trial key TRIAL is used)
//!   CTRADER_ACCESS_TOKEN      your Spotware access token; without it your browser is used
//!   CTRADER_ACCOUNT_NUMBER    the demo account to use; without it you are asked

use std::error::Error;
use std::process::ExitCode;

use metarpc_ctrader::proto::ProviderAccount;
use metarpc_ctrader::CTraderAccount;

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

async fn sign_in(account: &CTraderAccount) -> Result<()> {
    if let Some(access) = setting("CTRADER_ACCESS_TOKEN") {
        // Without a refresh token: the service would use it up.
        account.authenticate_with_tokens(access, "").await?;
        return Ok(());
    }
    let started = account.begin_browser_sign_in().await?;
    println!("Open this address in your own browser and allow access:");
    println!("{}", started.authorize_url);
    account.complete_browser_sign_in(&started).await?;
    Ok(())
}

fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn show(account: &ProviderAccount) -> String {
    let kind = if account.live { "LIVE" } else { "demo" };
    let a = account;
    format!("{} {} {} {kind}", a.account_number, a.name, a.currency)
}

/// Shows the accounts and returns the demo account you choose.
pub fn choose(accounts: Vec<ProviderAccount>) -> Result<ProviderAccount> {
    if accounts.is_empty() {
        return Err("This sign-in has no accounts.".into());
    }
    for account in &accounts {
        println!("{}", show(account));
    }
    let wanted = match setting("CTRADER_ACCOUNT_NUMBER") {
        Some(number) => number,
        None => {
            println!("Account number to use:");
            let mut line = String::new();
            std::io::stdin().read_line(&mut line)?;
            line.trim().to_string()
        }
    };
    let found = accounts.into_iter().find(|a| a.account_number == wanted);
    match found {
        None => Err("That is not one of the accounts above.".into()),
        Some(account) if account.live => Err("The examples use demo accounts only.".into()),
        Some(account) => Ok(account),
    }
}

/// Connects the account you choose, runs one example and disconnects, whatever happens.
pub async fn connected(
    account: &CTraderAccount,
    run: impl AsyncFnOnce(&CTraderAccount) -> Result<()>,
) -> Result<()> {
    sign_in(account).await?;
    let chosen = choose(account.accounts())?;
    let result = match account.connect(chosen.account_id).await {
        Ok(_) => run(account).await,
        Err(error) => Err(error.into()),
    };
    // Also when the answer of connect was lost: that connection may be open and billed.
    if let Err(error) = account.disconnect_all().await {
        eprintln!("Not disconnected, so still billed: {error}");
    }
    result
}

/// What every example's `main` does.
pub async fn start(run: impl AsyncFnOnce(&CTraderAccount) -> Result<()>) -> ExitCode {
    let result = match CTraderAccount::from_env() {
        Ok(account) => connected(&account, run).await,
        Err(error) => Err(error.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
