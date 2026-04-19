//! VetAnvil Goose - Soft fork of the Goose AI agent framework
//!
//! This crate provides a sandboxed AI agent with VetAnvil-specific MCP extensions.
//! It runs inside Firecracker microVMs for isolation, with pre-warmed VM pools
//! for low-latency session startup.

pub mod agent;
pub mod config;
pub mod error;
pub mod extensions;
pub mod messaging;
pub mod sandbox;
pub mod server;
pub mod session;

pub use agent::Agent;
pub use config::Config;
pub use error::{Error, Result};
pub use server::Server;
pub use session::{Session, SessionManager};

use std::sync::Arc;

/// Core Goose agent with VetAnvil extensions
pub struct Goose {
    config: Arc<Config>,
    session_manager: Arc<SessionManager>,
    agent: Arc<Agent>,
}

impl Goose {
    /// Create a new Goose instance with the given configuration
    pub fn new(config: Config) -> Result<Self> {
        let config = Arc::new(config);
        let session_manager = Arc::new(SessionManager::new(config.clone())?);
        let agent = Arc::new(Agent::new(config.clone())?);

        Ok(Self {
            config,
            session_manager,
            agent,
        })
    }

    /// Start a new session with the given parameters
    pub async fn start_session(&self, params: SessionParams) -> Result<Session> {
        self.session_manager.create(params).await
    }

    /// Get the session manager
    pub fn session_manager(&self) -> &SessionManager {
        &self.session_manager
    }

    /// Get the underlying agent
    pub fn agent(&self) -> &Agent {
        &self.agent
    }
}

/// Parameters for creating a new session
#[derive(Debug, Clone)]
pub struct SessionParams {
    pub user_id: uuid::Uuid,
    pub title: Option<String>,
    pub working_dir: std::path::PathBuf,
    pub extensions: Vec<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
}

impl Default for SessionParams {
    fn default() -> Self {
        Self {
            user_id: uuid::Uuid::new_v4(),
            title: None,
            working_dir: std::path::PathBuf::from("/tmp"),
            extensions: vec![
                "vetanvil-documents".to_string(),
                "vetanvil-profile".to_string(),
            ],
            provider: None,
            model: None,
        }
    }
}

/// Re-export MCP types for extension development
pub mod mcp {
    pub use rmcp::ServerHandler;
    pub use rmcp::model::*;
    pub use rmcp::{ErrorData, tool};
}
