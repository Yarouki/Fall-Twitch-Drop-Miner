//! The GraphQL transport.

pub mod envelope;

use std::sync::Arc;
use std::time::Duration;

use fall_model::{AccessToken, FallError, Result};
use reqwest::StatusCode;
use serde_json::Value;

use crate::consts::{ERROR_BODY_EXCERPT, GQL_ATTEMPTS, GQL_BACKOFF_STEP, GQL_BODY_LIMIT, GQL_RETRYABLE_SLEEP, GQL_URL};
use crate::http::{CommonHeaders, excerpt, oauth_header, read_limited, transport_error};
use crate::limiter::SpacingLimiter;
use envelope::BodyClass;

/// One operation's answer after server-error repair.
#[derive(Debug, Clone, PartialEq)]
pub struct OperationAnswer {
    /// `extensions.operationName`, else the request's name at the same index.
    pub name: String,
    pub data: Value,
    /// Error messages; empty on success.
    pub errors: Vec<String>,
}

impl OperationAnswer {
    /// The answer as `FallError::Gql` when it has errors.
    pub fn into_result(self) -> Result<Value> {
        if self.errors.is_empty() {
            Ok(self.data)
        } else {
            Err(FallError::Gql { operation: self.name, messages: self.errors })
        }
    }
}

/// What `post_partial` keeps: successful data in request order (failed ones removed, so
/// positions shift) and the failures.
#[derive(Debug, Clone, Default)]
pub struct PartialAnswer {
    pub data: Vec<Value>,
    pub failures: Vec<FallError>,
}

/// The sleeps of the attempt loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RetryTiming {
    /// Attempt `n` (0-based) sleeps `(n + 1) * backoff_step` after a failure.
    pub backoff_step: Duration,
    /// Sleep before the one retry of a retryable body.
    pub retryable_sleep: Duration,
}

impl RetryTiming {
    pub(crate) const TWITCH: Self = Self { backoff_step: GQL_BACKOFF_STEP, retryable_sleep: GQL_RETRYABLE_SLEEP };

    /// The sleep after failed attempt `attempt` (0-based): 2 s, 4 s, 6 s, 8 s.
    pub(crate) fn backoff(&self, attempt: u32) -> Duration {
        self.backoff_step * (attempt + 1)
    }
}

/// Whether a request carries the user's token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Credentials {
    Token,
    None,
}

/// Sends batches of persisted operations with the user's token.
#[derive(Debug, Clone)]
pub struct GqlTransport {
    http: reqwest::Client,
    token: AccessToken,
    headers: CommonHeaders,
    limiter: Arc<SpacingLimiter>,
    url: String,
    timing: RetryTiming,
}

impl GqlTransport {
    pub fn new(
        http: reqwest::Client,
        token: AccessToken,
        headers: CommonHeaders,
        limiter: Arc<SpacingLimiter>,
    ) -> Self {
        Self { http, token, headers, limiter, url: GQL_URL.to_owned(), timing: RetryTiming::TWITCH }
    }

    /// Points the transport at another endpoint, such as a local server.
    pub(crate) fn with_endpoint(mut self, url: impl Into<String>, timing: RetryTiming) -> Self {
        self.url = url.into();
        self.timing = timing;
        self
    }

    /// POSTs `operations` as one JSON array with `Authorization: OAuth <token>`. Up to 4
    /// attempts, each after a limiter wait: 401 is `FallError::Unauthorized` at once; a
    /// retryable body gets one 5 s retry; transient bodies, 429 and 5xx back off `(n+1)*2 s`;
    /// other statuses fail with a 200-char excerpt.
    pub async fn post(&self, operations: &[Value]) -> Result<Vec<OperationAnswer>> {
        if operations.is_empty() {
            return Ok(Vec::new());
        }
        let payload = serde_json::to_vec(operations)
            .map_err(|error| FallError::Decode(format!("the GraphQL request could not be written: {error}")))?;
        let names: Vec<&str> =
            operations.iter().map(|op| op.get("operationName").and_then(Value::as_str).unwrap_or_default()).collect();
        let answers = self.send(payload, &names, Credentials::Token).await?;
        Ok(envelope::decode(&answers, &names))
    }

    /// One operation sent without the `Authorization` header, for public data a client might
    /// refuse to answer with the user's token. Same limiter and attempt loop as [`Self::post`].
    pub async fn post_one_public(&self, operation: Value) -> Result<Value> {
        let names = [operation.get("operationName").and_then(Value::as_str).unwrap_or_default()];
        let payload = serde_json::to_vec(std::slice::from_ref(&operation))
            .map_err(|error| FallError::Decode(format!("the GraphQL request could not be written: {error}")))?;
        let answers = self.send(payload, &names, Credentials::None).await?;
        envelope::decode(&answers, &names)
            .into_iter()
            .next()
            .ok_or_else(|| FallError::Decode("the GraphQL answer was empty.".into()))?
            .into_result()
    }

    /// The attempt loop. Returns the decoded answer array of the first usable body.
    async fn send(&self, payload: Vec<u8>, names: &[&str], credentials: Credentials) -> Result<Vec<Value>> {
        let mut last_error = FallError::Transport("no attempt was made".into());
        let mut retried = false;
        for attempt in 0..GQL_ATTEMPTS {
            self.limiter.wait().await;
            match self.attempt(payload.clone(), credentials).await {
                Err(error) => last_error = error,
                Ok((StatusCode::UNAUTHORIZED, _)) => return Err(FallError::Unauthorized),
                Ok((StatusCode::OK, body)) => {
                    let answers: Vec<Value> = serde_json::from_slice(&body).map_err(|error| {
                        FallError::Decode(format!("the GraphQL answer is not a list of operations: {error}"))
                    })?;
                    if !retried && envelope::classify(&answers) == BodyClass::Retryable {
                        // Twitch reports these now and then and answers cleanly on a retry,
                        // which is cheaper than failing the whole refresh.
                        retried = true;
                        // Reported if this was the last attempt.
                        last_error = FallError::Gql {
                            operation: envelope::answer_name(&answers, names, 0),
                            messages: vec!["Twitch asked for a retry on the last attempt".into()],
                        };
                        tokio::time::sleep(self.timing.retryable_sleep).await;
                        continue;
                    }
                    match envelope::first_transient(&answers) {
                        Some((index, message)) => {
                            let operation = envelope::answer_name(&answers, names, index);
                            last_error = FallError::Gql { operation, messages: vec![message] };
                        }
                        None => return Ok(answers),
                    }
                }
                Ok((status, _)) if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() => {
                    last_error = FallError::HttpStatus { status: status.as_u16(), body: String::new() };
                }
                Ok((status, body)) => {
                    return Err(FallError::HttpStatus {
                        status: status.as_u16(),
                        body: excerpt(&body, ERROR_BODY_EXCERPT),
                    });
                }
            }
            tokio::time::sleep(self.timing.backoff(attempt)).await;
        }
        Err(last_error)
    }

    /// One POST: the status and the body, or the transport error.
    async fn attempt(&self, payload: Vec<u8>, credentials: Credentials) -> Result<(StatusCode, Vec<u8>)> {
        let mut request = self
            .headers
            .apply(self.http.post(&self.url))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(payload);
        if credentials == Credentials::Token {
            request = request.header(reqwest::header::AUTHORIZATION, oauth_header(&self.token)?);
        }
        let response = request.send().await.map_err(transport_error)?;
        let status = response.status();
        let body = read_limited(response, GQL_BODY_LIMIT).await?;
        Ok((status, body))
    }

    /// Every operation must succeed, else the first failure is returned.
    pub async fn post_all(&self, operations: &[Value]) -> Result<Vec<Value>> {
        self.post(operations).await?.into_iter().map(OperationAnswer::into_result).collect()
    }

    /// Exactly one operation; an empty answer is `FallError::Decode`.
    pub async fn post_one(&self, operation: Value) -> Result<Value> {
        self.post_all(std::slice::from_ref(&operation))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| FallError::Decode("the GraphQL answer was empty.".into()))
    }

    /// Keeps the data of successful operations and returns failures apart.
    pub async fn post_partial(&self, operations: &[Value]) -> Result<PartialAnswer> {
        let mut partial = PartialAnswer::default();
        for answer in self.post(operations).await? {
            match answer.into_result() {
                Ok(data) => partial.data.push(data),
                Err(failure) => partial.failures.push(failure),
            }
        }
        Ok(partial)
    }
}
