//! Messaging types for Goose

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A message in a conversation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    /// Unique message ID
    pub id: Uuid,

    /// Role of the message sender
    pub role: MessageRole,

    /// Message content (can be text or structured content)
    pub content: Vec<ContentPart>,

    /// Tool calls made in this message
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,

    /// Tool results for this message
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_results: Option<Vec<ToolResult>>,

    /// Timestamp
    pub timestamp: DateTime<Utc>,
}

impl Message {
    /// Create a new text message
    pub fn text(role: MessageRole, text: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            role,
            content: vec![ContentPart::Text { text: text.into() }],
            tool_calls: None,
            tool_results: None,
            timestamp: Utc::now(),
        }
    }

    /// Get the text content of this message
    pub fn text_content(&self) -> String {
        self.content
            .iter()
            .filter_map(|part| match part {
                ContentPart::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("")
    }
}

/// Role of a message sender
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    System,
    User,
    Assistant,
    Tool,
}

/// A part of a message's content
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentPart {
    /// Text content
    Text { text: String },

    /// Resource reference (e.g., document)
    Resource { resource: Resource },

    /// Image (base64 encoded)
    Image { data: String, mime_type: String },
}

/// Resource reference
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    /// Resource URI
    pub uri: String,

    /// Optional resource name
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    /// Optional MIME type
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,

    /// Optional text content (if embedded)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A tool call
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    /// Unique ID for this tool call
    pub id: String,

    /// Name of the tool to call
    pub name: String,

    /// Arguments for the tool
    pub arguments: serde_json::Value,
}

/// Result of a tool execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    /// ID of the tool call this is a result for
    pub tool_call_id: String,

    /// Result content
    pub content: String,

    /// Whether this result represents an error
    pub is_error: bool,
}

/// Request to create a session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSessionRequest {
    /// Session title (optional)
    pub title: Option<String>,

    /// Extensions to enable
    #[serde(default)]
    pub extensions: Vec<String>,

    /// Working directory
    #[serde(default = "default_working_dir")]
    pub working_dir: std::path::PathBuf,

    /// LLM provider (optional, uses default if not specified)
    pub provider: Option<String>,

    /// Model (optional)
    pub model: Option<String>,
}

fn default_working_dir() -> std::path::PathBuf {
    std::path::PathBuf::from("/tmp")
}

/// Response after creating a session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSessionResponse {
    /// Session ID
    pub id: Uuid,

    /// Session title
    pub title: String,

    /// Created timestamp
    pub created_at: DateTime<Utc>,
}

/// Request to send a message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendMessageRequest {
    /// Session ID
    pub session_id: Uuid,

    /// Message content
    pub content: String,

    /// Attached document/resource IDs
    #[serde(default)]
    pub attachments: Vec<String>,
}

/// Response to a message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendMessageResponse {
    /// Message ID
    pub id: Uuid,

    /// Response content
    pub content: String,

    /// Tool calls made
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,

    /// Tool results
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_results: Option<Vec<ToolResult>>,
}

/// WebSocket message types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebSocketMessage {
    /// Client sending a message
    UserMessage {
        content: String,
        attachments: Vec<String>,
    },

    /// Server sending a response chunk
    AssistantChunk {
        chunk: String,
    },

    /// Server indicating tool call
    ToolCall {
        call: ToolCall,
    },

    /// Server sending tool result
    ToolResult {
        result: ToolResult,
    },

    /// Error message
    Error {
        message: String,
    },

    /// Ping/pong for keepalive
    Ping,
    Pong,

    /// Message complete
    Done,
}
