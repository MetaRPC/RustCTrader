# RustCTrader SDK: Rust SDK for the MetaRPC CTrader API

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

Read accounts, stream prices and trade on CTrader from Rust. You talk to the MetaRPC cloud over gRPC, so you run no trading terminal.

> **Demo accounts only for now.** The production service currently accepts CTrader demo accounts, not live ones.

> **An open connection costs money until you disconnect it.** The first hour is the minimum. Ending your program or calling `close()` does
> not stop it. `account.disconnect_all()` closes everything that is open and returns what it could not close. Open positions stay at the
> broker.

> **Without a key you get a trial.** It lasts about 15 minutes, with 3 connections per sign-in, and the service chooses the connection
> ids. Never trade unattended with it.

**Before you connect.** [Estimate the cost](https://mrpc.pro/tools/terminal-cost?lang=en&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_en). Select **cTrader / TradeLocker**, set the number of connected accounts and enter zero copiers for an API-only estimate. [Preview the Rust REST request](https://livecodes.io/?mode=result&config=https://raw.githubusercontent.com/MetaRPC/MetaRPC/0243b5b48ba2d9336d17efe451fc492f5b6d1d2a/request-lab/livecodes.json&htmlAttrs=data-lab%3D%22ct--rust%22) without credentials. [Check the public cTrader REST contract](https://mrpc.pro/openapi/ct.json) or [run the Postman and Bruno checks](https://github.com/MetaRPC/MetaRPC/tree/main/api-clients). The SDK below uses gRPC.

<details>
<summary>Cost calculator in 16 languages</summary>

[English](https://mrpc.pro/tools/terminal-cost?lang=en&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_en) · [Español](https://mrpc.pro/tools/terminal-cost?lang=es&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_es) · [Português](https://mrpc.pro/tools/terminal-cost?lang=pt&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_pt) · [Français](https://mrpc.pro/tools/terminal-cost?lang=fr&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_fr) · [Русский](https://mrpc.pro/tools/terminal-cost?lang=ru&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_ru) · [中文](https://mrpc.pro/tools/terminal-cost?lang=zh&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_zh) · [日本語](https://mrpc.pro/tools/terminal-cost?lang=ja&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_ja) · [한국어](https://mrpc.pro/tools/terminal-cost?lang=ko&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_ko) · [العربية](https://mrpc.pro/tools/terminal-cost?lang=ar&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_ar) · [हिन्दी](https://mrpc.pro/tools/terminal-cost?lang=hi&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_hi) · [Bahasa Indonesia](https://mrpc.pro/tools/terminal-cost?lang=id&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_id) · [Türkçe](https://mrpc.pro/tools/terminal-cost?lang=tr&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_tr) · [Tiếng Việt](https://mrpc.pro/tools/terminal-cost?lang=vi&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_vi) · [ไทย](https://mrpc.pro/tools/terminal-cost?lang=th&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_th) · [বাংলা](https://mrpc.pro/tools/terminal-cost?lang=bn&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_bn) · [اردو](https://mrpc.pro/tools/terminal-cost?lang=ur&utm_source=github&utm_medium=referral&utm_campaign=provider_sdk_setup&utm_content=rustctrader_ur)

</details>

## Install

Rust 1.88 or newer. The crate is not on crates.io. Add it from this repository:

```bash
cargo new my-bot
cd my-bot
cargo add metarpc-ctrader --git https://github.com/MetaRPC/RustCTrader.git
cargo add tokio --features full
```

You need a C compiler, because the TLS library `ring` has some C code: `gcc` or `clang` on Linux and macOS, the MSVC build tools or
MinGW-w64 on Windows. You do not need `protoc`.

## Quick start

```rust
use metarpc_ctrader::{to_decimal, CTraderAccount};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[tokio::main]
async fn main() -> Result<()> {
    // Get your API key at https://mrpc.pro/my
    let account = CTraderAccount::new("your_mrpc_api_key")?;
    let guard = account.disconnect_guard(); // disconnects also after a panic
    let result = tokio::select! {
        result = read_account(&account) => result,
        _ = tokio::signal::ctrl_c() => {
            println!("stopped");
            Ok(())
        }
    };
    for failed in guard.finish().await {
        eprintln!("still open and billed: {} {}", failed.connection_id, failed.error);
    }
    result
}

async fn read_account(account: &CTraderAccount) -> Result<()> {
    // Sign in through your browser
    let sign_in = account.begin_browser_sign_in().await?;
    println!("{}", sign_in.authorize_url); // open this in your own browser
    account.complete_browser_sign_in(&sign_in).await?;

    // Show the accounts and let the user choose one
    let accounts = account.accounts();
    for a in &accounts {
        let kind = if a.live { "LIVE" } else { "demo" };
        println!("{} {} {} {kind}", a.account_number, a.name, a.currency);
    }
    let wanted = std::env::var("ACCOUNT_NUMBER")?; // what the user chose
    let chosen = accounts.iter().find(|a| a.account_number == wanted);
    let chosen = chosen.ok_or("that is not one of the accounts above")?;
    if chosen.live {
        return Err("demo accounts only".into());
    }
    account.connect(chosen.account_id.as_str()).await?;

    let summary = account.account_summary().await?;
    println!("{:?} {}", to_decimal(&summary.balance)?, summary.currency);
    Ok(())
}
```

Keep passwords and keys out of your source files. The examples read them from environment variables.

## Examples

```bash
git clone https://github.com/MetaRPC/RustCTrader.git
cd RustCTrader
cargo run --example quickstart
```

| File | What it does |
| :-- | :-- |
| [quickstart.rs](examples/quickstart.rs) | reads the account and one price |
| [streaming.rs](examples/streaming.rs) | prints live prices for 30 seconds |
| [low_level.rs](examples/low_level.rs) | raw requests and replies |
| [trading.rs](examples/trading.rs) | opens, protects and closes a small position, demo accounts only |

They ask which account to use and refuse live accounts. They disconnect after an error, a panic and Ctrl+C. They read `MRPC_API_KEY` and
`CTRADER_ACCESS_TOKEN`. Without the token they use your browser.

## What happens on Ctrl+C

Rust does **not** clean up by itself on Ctrl+C, SIGTERM or SIGHUP (the terminal closes). The process just ends, the connection stays open
and billed, and positions stay open. Your program must catch the signal, as the examples do (`tokio::signal`). The quick start catches only
Ctrl+C. Once tokio has caught a signal, a second one does not kill the clean-up.

| When | What the trading example does |
| :-- | :-- |
| before the buy | sends nothing, disconnects |
| after the buy | tries once to close the position, then disconnects |
| something goes wrong after the buy | prints `WARNING: position <id> may still be open` |
| the answer of the buy is lost, or names no position | prints the warning and touches nothing: a new position can belong to another program |
| the window is closed (Windows) | prints the warnings first, then sends the close, and disconnects when the close is answered or 2 seconds after it was sent |

Windows ends a program about 5 seconds after its window was closed. The trading example uses 4 of them. When the broker or the network is
slower than that, the position and the connection stay open. Only the warnings are certain. Ctrl+C has no such limit.

`kill -9`, a power cut and `std::process::exit` cannot be caught. With `panic = "abort"` in your Cargo.toml nothing is cleaned up after a
panic. `println!` panics when nobody reads the output any more (`| head`, a closed terminal): the examples print with a function that does not.

## Three layers

| Type | Use it for |
| :-- | :-- |
| `CTraderAccount` | every API call, one method each |
| `CTraderService` | `Decimal` values, symbol names, waiting for results |
| `CTraderSugar` | one-line trading: `buy_market_and_wait`, `protect`, `close` |

## Good to know

- **Quantities are units, not lots.** One standard lot of EURUSD is 100000 units.
- **A missing value means "not available", never zero.** `to_decimal` then returns `None`.
- **Numbers are `Decimal` or integers.** A float does not compile.
- **A trading call is sent exactly once.** If its answer is lost you get `Error::TradeOutcomeUnknown`. Call `resolve_outcome` and check your positions. Do not send the order again blindly.
- **A trade you drop is remembered.** A timeout or an aborted task drops the future, and then it cannot return an error. Ask `account.take_dropped_trades()`.
- **The first answer is often `SUBMITTED`.** The result is not known yet. `wait_for_result` asks until there is one.
- **`COMPLETED` means the processing finished, not that everything was filled.** `buy_market_and_wait` gives you the real position.
- **Only the position that the command names is yours.** Without that, `fill.position` is `None`, and `fill.candidates` holds what is new or has changed. The same size proves nothing.
- **A netting account adds an order to your older position, or closes it.** `fill.existed_before`, `fill.filled` and `fill.older_changed` tell you. Close only the units you bought: `close_units`. `close` closes everything.
- A command can also come back as `EXECUTION_UNKNOWN`. It is neither success nor failure.
- A refused trade is not an error. It comes back as a command with the state `REJECTED` and an `error_code`.
- cTrader does not accept a stop loss or take profit on a market order. Open the position, then call `protect`.
- **A refresh token is used up** when you pass it to `authenticate_with_tokens`.
- **Every call stays on the connection that was in use when you made it.** Connecting another account never moves an order or a stream.
- Reads are retried up to twice when the service is briefly unavailable. Streams reconnect by themselves, also when the service ends them for an update.
- The code of an error, `error.code()`, is a stable reason such as `TERMINAL_INSTANCE_NOT_FOUND`.

More in [docs](docs/index.md).

## Tests

```bash
cargo test
```

The tests use a fake service inside the test process. They send nothing to the network.

## Links

- REST console: https://ct.mrpc.pro/apiui
- Portal and API keys: https://mrpc.pro/my

## License

[MIT](LICENSE)
