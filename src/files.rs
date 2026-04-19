//! Files API client.
//!
//! Implements the Anthropic Files API, which allows uploading documents
//! referenced by `file_id` from subsequent Messages API calls. Useful for
//! PDFs, images, and plaintext context that should be cached across
//! requests.
//!
//! See <https://docs.claude.com/en/api/files> for the full specification.
//!
//! # Beta header
//!
//! Uploads and management require the `files-api-2025-04-14` beta header at
//! the time of writing. This client attaches the header automatically.

use reqwest::multipart;
use reqwest::header::{HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

use crate::client::Anthropic;
use crate::error::{Error, Result};

/// Beta header required for Files API endpoints.
const FILES_API_BETA: &str = "files-api-2025-04-14";

/// Metadata about a file stored on Anthropic's servers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileMetadata {
    /// The unique file identifier (e.g. `file_...`).
    pub id: String,
    /// Discriminator, always `"file"`.
    #[serde(default = "default_file_type")]
    pub r#type: String,
    /// Original upload filename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// Size of the stored file in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// MIME type declared at upload time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Whether this file may be referenced from Messages API calls.
    #[serde(default)]
    pub downloadable: bool,
    /// RFC3339 timestamp when the file was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
}

fn default_file_type() -> String {
    "file".to_string()
}

/// Paginated list response from `GET /v1/files`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileList {
    /// The files in this page.
    pub data: Vec<FileMetadata>,
    /// ID of the first item (for `before_id` pagination).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_id: Option<String>,
    /// ID of the last item (for `after_id` pagination).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_id: Option<String>,
    /// Whether additional pages exist.
    #[serde(default)]
    pub has_more: bool,
}

/// Files sub-client.
#[derive(Debug, Clone)]
pub struct Files<'a> {
    client: &'a Anthropic,
}

/// Alias used by library re-exports.
pub type FilesClient<'a> = Files<'a>;

impl Anthropic {
    /// Access the Files sub-client.
    pub fn files(&self) -> Files<'_> {
        Files { client: self }
    }
}

impl<'a> Files<'a> {
    fn headers(&self) -> HeaderMap {
        let mut headers = self.client.default_headers_public();
        // The multipart form sets its own content-type boundary; drop the
        // cached JSON content-type so reqwest can install the correct one.
        headers.remove(reqwest::header::CONTENT_TYPE);
        headers.insert("anthropic-beta", HeaderValue::from_static(FILES_API_BETA));
        headers
    }

    fn json_headers(&self) -> HeaderMap {
        let mut headers = self.client.default_headers_public();
        headers.insert("anthropic-beta", HeaderValue::from_static(FILES_API_BETA));
        headers
    }

    /// Upload a file via multipart/form-data.
    ///
    /// Callers are responsible for constructing the [`multipart::Form`] with
    /// the `file` part, e.g.:
    ///
    /// ```ignore
    /// let part = reqwest::multipart::Part::bytes(bytes)
    ///     .file_name("doc.pdf")
    ///     .mime_str("application/pdf")?;
    /// let form = reqwest::multipart::Form::new().part("file", part);
    /// let meta = client.files().upload(form).await?;
    /// ```
    pub async fn upload(&self, form: multipart::Form) -> Result<FileMetadata> {
        let url = self.client.build_url_public("files");
        let response = self
            .client
            .inner_http_client()
            .post(&url)
            .headers(self.headers())
            .multipart(form)
            .send()
            .await
            .map_err(|e| {
                Error::http_client(format!("Files upload request failed: {e}"), Some(Box::new(e)))
            })?;
        if !response.status().is_success() {
            return Err(process_files_error(response).await);
        }
        response.json::<FileMetadata>().await.map_err(|e| {
            Error::serialization(
                format!("Failed to parse Files upload response: {e}"),
                Some(Box::new(e)),
            )
        })
    }

    /// List uploaded files.
    pub async fn list(
        &self,
        after_id: Option<&str>,
        before_id: Option<&str>,
        limit: Option<u32>,
    ) -> Result<FileList> {
        let url = self.client.build_url_public("files");
        let mut query: Vec<(String, String)> = Vec::new();
        if let Some(id) = after_id {
            query.push(("after_id".to_string(), id.to_string()));
        }
        if let Some(id) = before_id {
            query.push(("before_id".to_string(), id.to_string()));
        }
        if let Some(l) = limit {
            query.push(("limit".to_string(), l.to_string()));
        }
        let mut req = self
            .client
            .inner_http_client()
            .get(&url)
            .headers(self.json_headers());
        for (k, v) in &query {
            req = req.query(&[(k, v)]);
        }
        let response = req.send().await.map_err(|e| {
            Error::http_client(format!("Files list request failed: {e}"), Some(Box::new(e)))
        })?;
        if !response.status().is_success() {
            return Err(process_files_error(response).await);
        }
        response.json::<FileList>().await.map_err(|e| {
            Error::serialization(
                format!("Failed to parse Files list response: {e}"),
                Some(Box::new(e)),
            )
        })
    }

    /// Retrieve metadata for a single file.
    pub async fn metadata(&self, file_id: &str) -> Result<FileMetadata> {
        let url = self.client.build_url_public(&format!("files/{file_id}"));
        let response = self
            .client
            .inner_http_client()
            .get(&url)
            .headers(self.json_headers())
            .send()
            .await
            .map_err(|e| {
                Error::http_client(
                    format!("Files metadata request failed: {e}"),
                    Some(Box::new(e)),
                )
            })?;
        if !response.status().is_success() {
            return Err(process_files_error(response).await);
        }
        response.json::<FileMetadata>().await.map_err(|e| {
            Error::serialization(
                format!("Failed to parse Files metadata: {e}"),
                Some(Box::new(e)),
            )
        })
    }

    /// Download raw file contents by id.
    ///
    /// Returns the file body as a `Vec<u8>`; stream the bytes yourself via
    /// [`reqwest::Client`] if you need backpressure.
    pub async fn download(&self, file_id: &str) -> Result<bytes::Bytes> {
        let url = self
            .client
            .build_url_public(&format!("files/{file_id}/content"));
        let response = self
            .client
            .inner_http_client()
            .get(&url)
            .headers(self.json_headers())
            .send()
            .await
            .map_err(|e| {
                Error::http_client(
                    format!("Files download request failed: {e}"),
                    Some(Box::new(e)),
                )
            })?;
        if !response.status().is_success() {
            return Err(process_files_error(response).await);
        }
        response.bytes().await.map_err(|e| {
            Error::http_client(
                format!("Failed to read file bytes: {e}"),
                Some(Box::new(e)),
            )
        })
    }

    /// Delete an uploaded file.
    pub async fn delete(&self, file_id: &str) -> Result<serde_json::Value> {
        let url = self.client.build_url_public(&format!("files/{file_id}"));
        let response = self
            .client
            .inner_http_client()
            .delete(&url)
            .headers(self.json_headers())
            .send()
            .await
            .map_err(|e| {
                Error::http_client(
                    format!("Files delete request failed: {e}"),
                    Some(Box::new(e)),
                )
            })?;
        if !response.status().is_success() {
            return Err(process_files_error(response).await);
        }
        response.json::<serde_json::Value>().await.map_err(|e| {
            Error::serialization(
                format!("Failed to parse Files delete response: {e}"),
                Some(Box::new(e)),
            )
        })
    }
}

async fn process_files_error(response: reqwest::Response) -> Error {
    let status = response.status().as_u16();
    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let body = response.text().await.unwrap_or_default();
    Error::api(status, Some("files_api_error".to_string()), body, request_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_metadata_roundtrip() {
        let json = serde_json::json!({
            "id": "file_abc",
            "type": "file",
            "filename": "doc.pdf",
            "size_bytes": 1024,
            "mime_type": "application/pdf",
            "downloadable": true
        });
        let meta: FileMetadata = serde_json::from_value(json).unwrap();
        assert_eq!(meta.id, "file_abc");
        assert_eq!(meta.size_bytes, Some(1024));
    }

    #[test]
    fn file_list_roundtrip() {
        let json = serde_json::json!({
            "data": [{
                "id": "file_abc",
                "type": "file",
                "downloadable": true
            }],
            "has_more": false
        });
        let list: FileList = serde_json::from_value(json).unwrap();
        assert_eq!(list.data.len(), 1);
        assert!(!list.has_more);
    }
}
