//! VetAnvil-specific MCP extensions

use async_trait::async_trait;
use rmcp::tool;
use serde_json::json;

use crate::agent::ToolDescription;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::extensions::Extension;
use crate::messaging::{ToolCall, ToolResult};

pub mod documents;
pub mod jobs;
pub mod profile;

pub use documents::DocumentsExtension;
pub use jobs::JobsExtension;
pub use profile::ProfileExtension;

/// Base trait for VetAnvil extensions with common functionality
#[async_trait]
pub trait VetanvilExtension: Extension {
    /// Get the service URL from config
    fn service_url(&self) -> &str;

    /// Make an authenticated HTTP request to a VetAnvil service
    async fn service_request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<reqwest::Response> {
        let client = reqwest::Client::new();
        let url = format!("{}{}", self.service_url(), path);

        let mut request = client.request(method, &url);

        // Add auth header if we have a service key
        // TODO: Implement proper service-to-service auth
        
        if let Some(body) = body {
            request = request.json(&body);
        }

        let response = request
            .send()
            .await
            .map_err(|e| Error::network(format!("Service request failed: {e}")))?;

        Ok(response)
    }

    /// Parse and return error from service response
    async fn handle_error(response: reqwest::Response) -> Error {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        Error::network(format!("Service error {}: {}", status, text))
    }
}

/// Common tool result helper
fn success_result(tool_call_id: impl Into<String>, content: impl Into<String>) -> ToolResult {
    ToolResult {
        tool_call_id: tool_call_id.into(),
        content: content.into(),
        is_error: false,
    }
}

fn error_result(tool_call_id: impl Into<String>, error: impl Into<String>) -> ToolResult {
    ToolResult {
        tool_call_id: tool_call_id.into(),
        content: error.into(),
        is_error: true,
    }
}
