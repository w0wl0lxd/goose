//! Message Batches API client.
//!
//! Implements the Anthropic Message Batches API, which allows submitting up to
//! 100,000 messages in a single batch for processing at reduced cost with
//! higher latency (typically under 1 hour).
//!
//! See <https://docs.claude.com/en/api/creating-message-batches> for the full
//! API specification.
//!
//! # Beta header
//!
//! As of 2026, the Message Batches API no longer requires a beta header on
//! `api.anthropic.com`; `anthropic-version: 2023-06-01` is sufficient. This
//! client will still accept the legacy `message-batches-2024-09-24` header if
//! callers need it for compatibility shims.

use std::pin::Pin;

use futures::{Stream, StreamExt};
use serde::{Deserialize, Serialize};

use crate::client::Anthropic;
use crate::error::{Error, Result};
use crate::types::{Message, MessageCreateParams};

/// Status of a message batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageBatchStatus {
    /// Processing has not yet completed; poll the status endpoint again later.
    InProgress,
    /// Batch processing is complete and results are available.
    Ended,
    /// The batch was explicitly cancelled by a client request.
    Canceling,
    /// The batch was cancelled (fully or partially) before completion.
    Cancelled,
    /// The batch expired before processing completed (>24 hour limit).
    Expired,
}

/// Breakdown of requests in a batch by outcome.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BatchRequestCounts {
    /// Number of requests still being processed.
    #[serde(default)]
    pub processing: u64,
    /// Number of requests that have succeeded.
    #[serde(default)]
    pub succeeded: u64,
    /// Number of requests that returned an API error.
    #[serde(default)]
    pub errored: u64,
    /// Number of requests that were cancelled.
    #[serde(default)]
    pub canceled: u64,
    /// Number of requests that expired before completion.
    #[serde(default)]
    pub expired: u64,
}

/// A single request to enqueue in a batch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BatchRequestItem {
    /// A developer-supplied identifier, returned alongside the result. Must be
    /// unique within the batch; the API uses this to pair requests and results.
    pub custom_id: String,
    /// The message parameters used for this batch entry, identical in shape to
    /// a direct call to [`Anthropic::send`].
    pub params: MessageCreateParams,
}

/// Top-level message batch resource as returned by the API.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MessageBatch {
    /// The unique identifier for the batch (e.g. `msgbatch_...`).
    pub id: String,
    /// Fixed discriminator; always `"message_batch"`.
    #[serde(default = "default_batch_type")]
    pub r#type: String,
    /// Current processing status.
    pub processing_status: MessageBatchStatus,
    /// Per-status request counts.
    #[serde(default)]
    pub request_counts: BatchRequestCounts,
    /// Endpoint from which to stream results; `None` until the batch has
    /// finished processing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub results_url: Option<String>,
    /// RFC3339 timestamp of batch creation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// RFC3339 timestamp of the last status change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    /// RFC3339 timestamp at which the batch expires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// RFC3339 timestamp when cancellation was requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_initiated_at: Option<String>,
    /// RFC3339 timestamp at which the archived batch will be purged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<String>,
}

fn default_batch_type() -> String {
    "message_batch".to_string()
}

/// Paginated list response from `GET /v1/messages/batches`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchList {
    /// The batches in this page.
    pub data: Vec<MessageBatch>,
    /// ID of the first item (for `before_id` pagination).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_id: Option<String>,
    /// ID of the last item (for `after_id` pagination).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_id: Option<String>,
    /// Whether there are more pages beyond this one.
    #[serde(default)]
    pub has_more: bool,
}

/// The message payload in a successful batch result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchResultMessage {
    /// Discriminator; `"succeeded"`, `"errored"`, `"canceled"`, or `"expired"`.
    #[serde(rename = "type")]
    pub result_type: String,
    /// The resulting message, present on success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Message>,
    /// The error body, present on errored results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<BatchResultError>,
}

/// An error attached to a single batch result entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchResultError {
    /// Fixed type marker (`"error"`).
    #[serde(rename = "type")]
    pub error_wrapper_type: String,
    /// The inner error payload.
    pub error: BatchResultErrorInner,
}

/// Inner error body returned by the batch results endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchResultErrorInner {
    /// Machine-readable error type (e.g. `"invalid_request_error"`).
    #[serde(rename = "type")]
    pub error_type: String,
    /// Human-readable message.
    pub message: String,
}

/// A single entry emitted from the results stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchResultEntry {
    /// The developer-supplied id that matches the corresponding request.
    pub custom_id: String,
    /// Outcome for this request.
    pub result: BatchResultMessage,
}

/// Sub-client for message batches operations.
#[derive(Debug, Clone)]
pub struct Batches<'a> {
    client: &'a Anthropic,
}

/// Typealias alias used in library re-exports.
pub type BatchesClient<'a> = Batches<'a>;

impl Anthropic {
    /// Access the Message Batches sub-client.
    ///
    /// Returns a [`Batches`] helper whose methods submit requests through this
    /// client's connection pool and authentication headers.
    pub fn batches(&self) -> Batches<'_> {
        Batches { client: self }
    }
}

#[derive(Serialize)]
struct CreateBatchRequest<'a> {
    requests: &'a [CreateBatchItem<'a>],
}

#[derive(Serialize)]
struct CreateBatchItem<'a> {
    custom_id: &'a str,
    params: &'a MessageCreateParams,
}

impl<'a> Batches<'a> {
    /// Create a new message batch.
    ///
    /// `requests` must not be empty; the API rejects empty batches.
    pub async fn create(&self, requests: Vec<BatchRequestItem>) -> Result<MessageBatch> {
        if requests.is_empty() {
            return Err(Error::validation(
                "batch `requests` must contain at least one item",
                Some("requests".to_string()),
            ));
        }
        let items: Vec<CreateBatchItem<'_>> = requests
            .iter()
            .map(|r| CreateBatchItem {
                custom_id: &r.custom_id,
                params: &r.params,
            })
            .collect();
        let body = CreateBatchRequest { requests: &items };
        let url = self.client.build_url_public("messages/batches");
        self.client.post_json(&url, &body).await
    }

    /// Retrieve current metadata for a batch by id.
    pub async fn retrieve(&self, batch_id: &str) -> Result<MessageBatch> {
        let url = self
            .client
            .build_url_public(&format!("messages/batches/{batch_id}"));
        self.client.get_json(&url, None).await
    }

    /// List existing batches, newest-first.
    pub async fn list(
        &self,
        after_id: Option<&str>,
        before_id: Option<&str>,
        limit: Option<u32>,
    ) -> Result<BatchList> {
        let url = self.client.build_url_public("messages/batches");
        let mut params: Vec<(String, String)> = Vec::new();
        if let Some(id) = after_id {
            params.push(("after_id".to_string(), id.to_string()));
        }
        if let Some(id) = before_id {
            params.push(("before_id".to_string(), id.to_string()));
        }
        if let Some(lim) = limit {
            params.push(("limit".to_string(), lim.to_string()));
        }
        let query = if params.is_empty() {
            None
        } else {
            Some(params)
        };
        self.client.get_json(&url, query.as_deref()).await
    }

    /// Request cancellation of an in-progress batch.
    ///
    /// Requests that have already started will continue to completion; only
    /// queued requests are cancelled.
    pub async fn cancel(&self, batch_id: &str) -> Result<MessageBatch> {
        let url = self
            .client
            .build_url_public(&format!("messages/batches/{batch_id}/cancel"));
        // Empty body POST; Anthropic accepts `{}` or no body.
        self.client.post_json(&url, &serde_json::json!({})).await
    }

    /// Permanently delete a batch (must be in a terminal state).
    pub async fn delete(&self, batch_id: &str) -> Result<serde_json::Value> {
        let url = self
            .client
            .build_url_public(&format!("messages/batches/{batch_id}"));
        self.client.delete_json(&url).await
    }

    /// Stream the JSONL results for a completed batch.
    ///
    /// Each yielded [`BatchResultEntry`] corresponds to exactly one input
    /// request identified by `custom_id`. The stream terminates when the
    /// server closes the response body.
    pub async fn results(
        &self,
        batch_id: &str,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<BatchResultEntry>> + Send + 'a>>> {
        let url = self
            .client
            .build_url_public(&format!("messages/batches/{batch_id}/results"));
        let bytes_stream = self.client.get_bytes_stream(&url).await?;
        let line_stream = futures::stream::try_unfold(
            (bytes_stream, Vec::<u8>::new()),
            move |(mut stream, mut buf)| async move {
                loop {
                    // Look for a newline in the current buffer first.
                    if let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                        let line = buf.drain(..=pos).collect::<Vec<u8>>();
                        let trimmed_len = line.len().saturating_sub(1);
                        let trimmed = &line[..trimmed_len];
                        if trimmed.is_empty() {
                            continue;
                        }
                        let entry = serde_json::from_slice::<BatchResultEntry>(trimmed)
                            .map_err(|e| {
                                Error::serialization(
                                    format!("Failed to parse batch result line: {e}"),
                                    Some(Box::new(e)),
                                )
                            })?;
                        return Ok(Some((entry, (stream, buf))));
                    }

                    // Need more bytes. Poll the underlying chunk stream.
                    match stream.next().await {
                        Some(Ok(chunk)) => {
                            buf.extend_from_slice(&chunk);
                        }
                        Some(Err(e)) => {
                            return Err(Error::streaming(
                                format!("Batch results stream error: {e}"),
                                Some(Box::new(e)),
                            ));
                        }
                        None => {
                            // Flush any final line without trailing newline.
                            if buf.is_empty() {
                                return Ok(None);
                            }
                            let line = std::mem::take(&mut buf);
                            let entry =
                                serde_json::from_slice::<BatchResultEntry>(&line).map_err(|e| {
                                    Error::serialization(
                                        format!("Failed to parse batch result line: {e}"),
                                        Some(Box::new(e)),
                                    )
                                })?;
                            return Ok(Some((entry, (stream, Vec::new()))));
                        }
                    }
                }
            },
        );
        Ok(Box::pin(line_stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_serde_roundtrip() {
        let s = serde_json::to_string(&MessageBatchStatus::InProgress).unwrap();
        assert_eq!(s, "\"in_progress\"");
        let v: MessageBatchStatus = serde_json::from_str("\"ended\"").unwrap();
        assert_eq!(v, MessageBatchStatus::Ended);
    }

    #[test]
    fn batch_deserializes_minimal() {
        let json = serde_json::json!({
            "id": "msgbatch_01",
            "type": "message_batch",
            "processing_status": "in_progress",
            "request_counts": { "processing": 2, "succeeded": 0, "errored": 0 }
        });
        let batch: MessageBatch = serde_json::from_value(json).unwrap();
        assert_eq!(batch.id, "msgbatch_01");
        assert_eq!(batch.processing_status, MessageBatchStatus::InProgress);
        assert_eq!(batch.request_counts.processing, 2);
    }

    #[test]
    fn request_item_shape() {
        let item = BatchRequestItem {
            custom_id: "id-1".to_string(),
            params: MessageCreateParams::default(),
        };
        let v = serde_json::to_value(&item).unwrap();
        assert_eq!(v["custom_id"], serde_json::Value::from("id-1"));
        assert!(v.get("params").is_some());
    }
}
