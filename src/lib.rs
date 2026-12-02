//! Rust SDK for the MetaRPC CTrader API: accounts, quotes, history, streaming and trading over gRPC.
//!
//! **Demo accounts only for now.**
//!
//! **An open connection is billed until `disconnect`.** The first hour is the minimum. Ending the program does not stop it.
//!
//! Source layout:
//! - [`proto`]: the generated messages and gRPC clients (committed under `package/`, no `protoc` needed);
//! - [`ctrader`]: the three layers, [`CTraderAccount`] (low), [`CTraderService`] (middle), [`CTraderSugar`] (top);
//! - [`helpers`]: errors, exact decimals and streams.
//!
//! Quantities are units, not lots. A missing value means "not available", never zero. A trading call is sent exactly once:
//! see [`TradeOutcomeUnknown`].

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod ctrader;
pub mod helpers;
pub mod proto;

pub use ctrader::account::{
    new_request_id, CTraderAccount, CTraderAccountBuilder, DisconnectGuard, FailedDisconnect,
    SentCommand, SentTrade,
};
pub use ctrader::service::{
    BidAsk, CTraderService, Fill, OrderOptions, OrderType, PreparedOrder, Side, Unresolved,
    WAIT_FOR_RESULT,
};
pub use ctrader::sign_in::CTraderSignIn;
pub use ctrader::sugar::{CTraderSugar, CloseOutcome, CloseResult};
pub use helpers::error::{ApiException, Error, Result, TradeOutcomeUnknown};
pub use helpers::stream::{EventStream, Reconnect, StreamStopper};
pub use helpers::values::{dec, to_decimal};

/// The decimal type of this crate.
pub use rust_decimal::Decimal;
/// The gRPC status codes.
pub use tonic::Code as StatusCode;
