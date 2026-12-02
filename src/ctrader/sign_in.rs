//! Browser sign-in. It is the only part that uses the REST API, on the same host.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tonic::Code;

use super::account::CTraderAccount;
use crate::helpers::error::{ApiException, Error, Result};
use crate::proto::ProviderAccount;

const MAX_ANSWER_BYTES: usize = 4 * 1024 * 1024;

type Answer = Result<(u16, Bytes), Box<dyn std::error::Error + Send + Sync>>;

/// A started browser sign-in. Keep both values private.
#[derive(Clone)]
pub struct CTraderSignIn {
    /// Open this address in the browser of the person who owns the account.
    pub authorize_url: String,
    /// Names this sign-in.
    pub state: String,
}

impl fmt::Debug for CTraderSignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CTraderSignIn { .. }")
    }
}

impl CTraderAccount {
    /// Starts a browser sign-in.
    ///
    /// Open `authorize_url` in the browser of the person who owns the account, then call
    /// [`complete_browser_sign_in`](Self::complete_browser_sign_in). Never send the address to somebody else.
    pub async fn begin_browser_sign_in(&self) -> Result<CTraderSignIn> {
        let body = r#"{"returnUrl":"https://mrpc.pro/my"}"#;
        let limit = self.call_timeout();
        let reply = self.rest("POST", "/OAuth/Begin", Some(body), limit).await;
        let reply = reply.map_err(|failed| failed.error)?;
        let sign_in = CTraderSignIn {
            authorize_url: text(&reply, "authorizeUrl"),
            state: text(&reply, "state"),
        };
        if sign_in.authorize_url.is_empty() || sign_in.state.is_empty() {
            return Err(bad_response("the answer has no sign-in address"));
        }
        Ok(sign_in)
    }

    /// [`complete_browser_sign_in_with`](Self::complete_browser_sign_in_with) for ten minutes, asking every two seconds.
    pub async fn complete_browser_sign_in(
        &self,
        sign_in: &CTraderSignIn,
    ) -> Result<Vec<ProviderAccount>> {
        let (timeout, poll) = (Duration::from_secs(600), Duration::from_secs(2));
        self.complete_browser_sign_in_with(sign_in, timeout, poll)
            .await
    }

    /// Waits until the person finished the browser sign-in. Show them the accounts and let them choose one before connecting.
    ///
    /// It keeps asking through network errors and busy answers (HTTP 429, 502, 503, 504). When the time is over it returns the last
    /// error, usually `OAUTH_PENDING`. After any error that is not a final `OAUTH_` code you may call it again with the same sign-in.
    pub async fn complete_browser_sign_in_with(
        &self,
        sign_in: &CTraderSignIn,
        timeout: Duration,
        poll_interval: Duration,
    ) -> Result<Vec<ProviderAccount>> {
        if poll_interval.is_zero() {
            let text = "the poll interval must be above zero";
            return Err(Error::InvalidArgument(text.into()));
        }
        let timeout = timeout.min(Duration::from_secs(24 * 60 * 60));
        let poll_interval = poll_interval.min(timeout.max(Duration::from_millis(1)));
        let deadline = Instant::now() + timeout;
        let path = format!("/OAuth/Result?state={}", percent_encoded(&sign_in.state));
        let reply = loop {
            // One question at least, and none longer than the time that is left.
            let left = deadline.saturating_duration_since(Instant::now());
            let limit = self.call_timeout().min(left.max(Duration::from_secs(1)));
            match self.rest("GET", &path, None, limit).await {
                Ok(reply) => break reply,
                Err(failed) if failed.ask_again && Instant::now() + poll_interval < deadline => {
                    tokio::time::sleep(poll_interval).await;
                }
                Err(failed) => return Err(failed.error),
            }
        };
        let grant_id = text(&reply, "grantId");
        if grant_id.is_empty() {
            return Err(bad_response("the answer has no grant"));
        }
        let list = reply.get("accounts").and_then(Value::as_array);
        let accounts: Vec<ProviderAccount> = list
            .into_iter()
            .flatten()
            .map(|a| ProviderAccount {
                account_id: text(a, "accountId"),
                account_number: text(a, "accountNumber"),
                name: text(a, "name"),
                currency: text(a, "currency"),
                live: a.get("live") == Some(&Value::Bool(true)),
            })
            .collect();
        self.signed_in(grant_id, accounts.clone());
        Ok(accounts)
    }

    async fn rest(
        &self,
        method: &str,
        path: &str,
        body: Option<&'static str>,
        limit: Duration,
    ) -> Result<Value, Failed> {
        let passing = |code: &str, text: &str, status: Code| Failed {
            error: ApiException::new(code, text, status).into(),
            ask_again: true,
        };
        let cannot = if tokio::runtime::Handle::try_current().is_err() {
            Some(Error::NoRuntime)
        } else {
            self.is_closed().then_some(Error::Closed)
        };
        if let Some(error) = cannot {
            return Err(Failed {
                error,
                ask_again: false,
            });
        }
        let (status, answer) =
            match tokio::time::timeout(limit, self.http(method, path, body)).await {
                Ok(Ok(answer)) => answer,
                Ok(Err(_)) => {
                    let text = "the service could not be reached";
                    return Err(passing("UNAVAILABLE", text, Code::Unavailable));
                }
                Err(_) => {
                    let text = "the call took too long";
                    return Err(passing("DEADLINE_EXCEEDED", text, Code::DeadlineExceeded));
                }
            };
        let reply: Option<Value> = serde_json::from_slice(&answer).ok();
        let reply = reply.filter(Value::is_object);
        if (200..300).contains(&status) {
            return reply.ok_or_else(|| Failed {
                error: bad_response("the sign-in answer is not JSON"),
                ask_again: false,
            });
        }
        let error = reply.as_ref().and_then(|r| r.get("error"));
        let field = |name| error.map(|e| text(e, name)).filter(|t| !t.is_empty());
        let reason = field("reason").unwrap_or_else(|| format!("HTTP_{status}"));
        let message = field("message").unwrap_or_else(|| reason.clone());
        let ask_again = match reason.as_str() {
            "OAUTH_PENDING" | "OAUTH_RATE_LIMITED" => true,
            reason if reason.starts_with("OAUTH_") => false,
            _ => matches!(status, 429 | 502 | 503 | 504),
        };
        Err(Failed {
            error: ApiException::new(reason, message, Code::Unknown).into(),
            ask_again,
        })
    }

    /// One request on a connection of its own: no redirects (the API key must not reach another host), no retries, no proxy.
    async fn http(&self, method: &str, path: &str, body: Option<&'static str>) -> Answer {
        let (secure, target) = self.endpoint();
        let mut key = http::HeaderValue::from_str(self.api_key())?;
        key.set_sensitive(true);
        let mut request = http::Request::builder()
            .method(method)
            .uri(path)
            .header("Host", target)
            .header("APIKey", key)
            .header("Accept", "application/json")
            .header("Connection", "close");
        if body.is_some() {
            request = request.header("Content-Type", "application/json");
        }
        let body = Bytes::from_static(body.unwrap_or_default().as_bytes());
        let request = request.body(Full::new(body))?;
        let tcp = TcpStream::connect(target).await?;
        if !secure {
            return exchange(tcp, request).await;
        }
        let roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let host = target.rsplit_once(':').map_or(target, |(host, _)| host);
        let name = ServerName::try_from(host.trim_matches(['[', ']']).to_string())?;
        let tls = tokio_rustls::TlsConnector::from(Arc::new(config));
        exchange(tls.connect(name, tcp).await?, request).await
    }
}

struct Failed {
    error: Error,
    /// Asking again later can help.
    ask_again: bool,
}

async fn exchange<S>(io: S, request: http::Request<Full<Bytes>>) -> Answer
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(io)).await?;
    let mut connection = tokio::task::JoinSet::from_iter([connection]); // ends when it is dropped
    let response = sender.send_request(request).await?;
    let status = response.status().as_u16();
    let body = Limited::new(response.into_body(), MAX_ANSWER_BYTES);
    let answer = body.collect().await?.to_bytes();
    connection.abort_all();
    Ok((status, answer))
}

fn bad_response(text: &str) -> Error {
    ApiException::new("BAD_RESPONSE", text, Code::Unknown).into()
}

fn text(value: &Value, name: &str) -> String {
    let text = value.get(name).and_then(Value::as_str);
    text.unwrap_or_default().to_string()
}

fn percent_encoded(text: &str) -> String {
    let mut encoded = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    encoded
}
