//! Extension system for Goose

use std::collections::HashMap;
use std::sync::Arc;

use dashmap::DashMap;
use rmcp::handler::ServerHandler;
use rmcp::model::*;

use crate::agent::ToolDescription;
use crate::config::Config;
use crate::error::{Error, Result, ToolError};
use crate::messaging::{ToolCall, ToolResult};
use crate::session::SessionId;

pub mod vetanvil;

/// Manages all extensions for the agent
pub struct ExtensionManager {
    config: Arc<Config>,
    /// Map of extension name to factory
    extensions: HashMap<String, ExtensionFactory>,
    /// Map of session ID to initialized extensions
    session_extensions: Arc<DashMap<SessionId, Vec<Box<dyn Extension>>>>,
}

impl ExtensionManager {
    /// Create a new extension manager
    pub fn new(config: Arc<Config>) -> Result<Self> {
        let mut extensions: HashMap<String, ExtensionFactory> = HashMap::new();

        // Register VetAnvil extensions
        extensions.insert(
            "vetanvil-documents".to_string(),
            ExtensionFactory::VetanvilDocuments,
        );
        extensions.insert(
            "vetanvil-profile".to_string(),
            ExtensionFactory::VetanvilProfile,
        );
        extensions.insert(
            "vetanvil-jobs".to_string(),
            ExtensionFactory::VetanvilJobs,
        );

        // TODO: Register built-in extensions based on config

        Ok(Self {
            config,
            extensions,
            session_extensions: Arc::new(DashMap::new()),
        })
    }

    /// Initialize an extension for a session
    pub async fn init_extension(
        &self,
        name: &str,
        session_id: SessionId,
    ) -> Result<()> {
        let factory = self
            .extensions
            .get(name)
            .ok_or_else(|| Error::extension(format!("Unknown extension: {}", name)))?;

        let extension = factory.create(self.config.clone()).await?;

        let mut session_exts = self
            .session_extensions
            .entry(session_id)
            .or_insert_with(Vec::new);
        session_exts.push(extension);

        tracing::info!("Initialized extension {} for session {}", name, session_id);

        Ok(())
    }

    /// Get tool descriptions from all active extensions
    pub async fn get_tool_descriptions(&self) -> Result<Vec<ToolDescription>> {
        let mut descriptions = vec![];

        // TODO: Query each extension for its tools
        // This is a placeholder implementation

        // Add VetAnvil document tools
        descriptions.push(ToolDescription {
            name: "list_documents".to_string(),
            description: "List the user's uploaded documents".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of documents to return",
                        "default": 10
                    }
                }
            }),
        });

        descriptions.push(ToolDescription {
            name: "search_documents".to_string(),
            description: "Search documents by content or name".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Search query"
                    }
                },
                "required": ["query"]
            }),
        });

        descriptions.push(ToolDescription {
            name: "get_profile".to_string(),
            description: "Get the user's profile information".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        });

        descriptions.push(ToolDescription {
            name: "search_jobs".to_string(),
            description: "Search for jobs matching criteria".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "keywords": {
                        "type": "string",
                        "description": "Job keywords to search for"
                    },
                    "location": {
                        "type": "string",
                        "description": "Job location (optional)"
                    }
                },
                "required": ["keywords"]
            }),
        });

        Ok(descriptions)
    }

    /// Execute a tool call
    pub async fn execute_tool(
        &self,
        session_id: SessionId,
        call: &ToolCall,
    ) -> Result<ToolResult> {
        // Find the extension that can handle this tool
        if let Some(extensions) = self.session_extensions.get(&session_id) {
            for ext in extensions.iter() {
                if ext.can_handle(&call.name) {
                    return ext.execute(call).await;
                }
            }
        }

        Err(Error::Tool(format!("No extension can handle tool: {}", call.name)))
    }

    /// Clean up extensions for a session
    pub async fn cleanup_session(&self, session_id: SessionId) -> Result<()> {
        self.session_extensions.remove(&session_id);
        tracing::info!("Cleaned up extensions for session {}", session_id);
        Ok(())
    }
}

/// Factory for creating extensions
#[derive(Clone)]
enum ExtensionFactory {
    VetanvilDocuments,
    VetanvilProfile,
    VetanvilJobs,
    // TODO: Add built-in extensions
}

impl ExtensionFactory {
    /// Create an extension instance
    async fn create(&self, config: Arc<Config>) -> Result<Box<dyn Extension>> {
        match self {
            ExtensionFactory::VetanvilDocuments => {
                let ext = vetanvil::DocumentsExtension::new(config).await?;
                Ok(Box::new(ext))
            }
            ExtensionFactory::VetanvilProfile => {
                let ext = vetanvil::ProfileExtension::new(config).await?;
                Ok(Box::new(ext))
            }
            ExtensionFactory::VetanvilJobs => {
                let ext = vetanvil::JobsExtension::new(config).await?;
                Ok(Box::new(ext))
            }
        }
    }
}

/// Trait for extensions
#[async_trait::async_trait]
pub trait Extension: Send + Sync {
    /// Get the name of this extension
    fn name(&self) -> &str;

    /// Check if this extension can handle a tool
    fn can_handle(&self, tool_name: &str) -> bool;

    /// Execute a tool call
    async fn execute(&self, call: &ToolCall) -> Result<ToolResult>;

    /// Get tool descriptions
    async fn tool_descriptions(&self) -> Result<Vec<ToolDescription>>;
}

/// Re-export VetAnvil extensions
pub use vetanvil::{DocumentsExtension, JobsExtension, ProfileExtension};
