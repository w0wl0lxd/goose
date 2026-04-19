//! Session management for Goose

use chrono::{DateTime, Utc};
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::messaging::Message;

/// Unique session identifier
pub type SessionId = Uuid;

/// Manages active sessions
pub struct SessionManager {
    config: Arc<Config>,
    sessions: Arc<DashMap<SessionId, Session>>,
}

impl SessionManager {
    /// Create a new session manager
    pub fn new(config: Arc<Config>) -> Result<Self> {
        Ok(Self {
            config,
            sessions: Arc::new(DashMap::new()),
        })
    }

    /// Create a new session
    pub async fn create(&self, params: crate::SessionParams) -> Result<Session> {
        let session_id = Uuid::new_v4();
        let now = Utc::now();

        let session = Session {
            id: session_id,
            user_id: params.user_id,
            title: params
                .title
                .unwrap_or_else(|| "New Conversation".to_string()),
            working_dir: params.working_dir,
            extensions: params.extensions,
            provider: params
                .provider
                .unwrap_or_else(|| self.config.provider.name.clone()),
            model: params.model,
            status: SessionStatus::Active,
            created_at: now,
            updated_at: now,
            last_activity: now,
            message_count: 0,
            tool_invocation_count: 0,
        };

        self.sessions.insert(session_id, session.clone());

        tracing::info!("Created session {} for user {}", session_id, params.user_id);

        Ok(session)
    }

    /// Get a session by ID
    pub fn get(&self, session_id: SessionId) -> Result<Session> {
        self.sessions
            .get(&session_id)
            .map(|s| s.clone())
            .ok_or_else(|| Error::session(format!("Session {} not found", session_id)))
    }

    /// Update a session
    pub fn update(&self, session: Session) -> Result<()> {
        if !self.sessions.contains_key(&session.id) {
            return Err(Error::session(format!("Session {} not found", session.id)));
        }

        self.sessions.insert(session.id, session);
        Ok(())
    }

    /// Delete a session
    pub fn delete(&self, session_id: SessionId) -> Result<()> {
        self.sessions
            .remove(&session_id)
            .ok_or_else(|| Error::session(format!("Session {} not found", session_id)))?;

        tracing::info!("Deleted session {}", session_id);
        Ok(())
    }

    /// List sessions for a user
    pub fn list_for_user(&self, user_id: Uuid) -> Vec<Session> {
        self.sessions
            .iter()
            .filter(|s| s.user_id == user_id)
            .map(|s| s.clone())
            .collect()
    }

    /// Update session activity timestamp
    pub fn touch(&self, session_id: SessionId) -> Result<()> {
        if let Some(mut session) = self.sessions.get_mut(&session_id) {
            session.last_activity = Utc::now();
            Ok(())
        } else {
            Err(Error::session(format!("Session {} not found", session_id)))
        }
    }

    /// Increment message count for a session
    pub fn increment_message_count(&self, session_id: SessionId) -> Result<()> {
        if let Some(mut session) = self.sessions.get_mut(&session_id) {
            session.message_count += 1;
            session.updated_at = Utc::now();
            Ok(())
        } else {
            Err(Error::session(format!("Session {} not found", session_id)))
        }
    }

    /// Get session count
    pub fn count(&self) -> usize {
        self.sessions.len()
    }

    /// Clean up expired sessions
    pub async fn cleanup_expired(&self) -> usize {
        let ttl = chrono::Duration::seconds(self.config.session.ttl_seconds as i64);
        let now = Utc::now();
        let mut expired = vec![];

        for entry in self.sessions.iter() {
            if now - entry.last_activity > ttl {
                expired.push(entry.id);
            }
        }

        let count = expired.len();
        for session_id in expired {
            self.sessions.remove(&session_id);
            tracing::info!("Cleaned up expired session {}", session_id);
        }

        count
    }
}

/// Session state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// Unique session ID
    pub id: SessionId,

    /// User who owns this session
    pub user_id: Uuid,

    /// Session title
    pub title: String,

    /// Working directory for this session
    pub working_dir: std::path::PathBuf,

    /// Enabled extensions
    pub extensions: Vec<String>,

    /// LLM provider
    pub provider: String,

    /// Model (optional, uses provider default if None)
    pub model: Option<String>,

    /// Session status
    pub status: SessionStatus,

    /// Created timestamp
    pub created_at: DateTime<Utc>,

    /// Last updated timestamp
    pub updated_at: DateTime<Utc>,

    /// Last activity timestamp
    pub last_activity: DateTime<Utc>,

    /// Number of messages in this session
    pub message_count: u32,

    /// Number of tool invocations
    pub tool_invocation_count: u32,
}

/// Session status
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Active,
    Inactive,
    Error,
}

/// Session storage trait for persistence
#[async_trait::async_trait]
pub trait SessionStore: Send + Sync {
    /// Create a new session
    async fn create(&self, session: &Session) -> Result<()>;

    /// Get a session by ID
    async fn get(&self, session_id: SessionId) -> Result<Option<Session>>;

    /// Update a session
    async fn update(&self, session: &Session) -> Result<()>;

    /// Delete a session
    async fn delete(&self, session_id: SessionId) -> Result<()>;

    /// List sessions for a user
    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Session>>;
}

/// In-memory session store (for testing/single-node)
pub struct InMemorySessionStore {
    sessions: Arc<DashMap<SessionId, Session>>,
}

impl InMemorySessionStore {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(DashMap::new()),
        }
    }
}

#[async_trait::async_trait]
impl SessionStore for InMemorySessionStore {
    async fn create(&self, session: &Session) -> Result<()> {
        self.sessions.insert(session.id, session.clone());
        Ok(())
    }

    async fn get(&self, session_id: SessionId) -> Result<Option<Session>> {
        Ok(self.sessions.get(&session_id).map(|s| s.clone()))
    }

    async fn update(&self, session: &Session) -> Result<()> {
        self.sessions.insert(session.id, session.clone());
        Ok(())
    }

    async fn delete(&self, session_id: SessionId) -> Result<()> {
        self.sessions.remove(&session_id);
        Ok(())
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Session>> {
        let sessions: Vec<Session> = self
            .sessions
            .iter()
            .filter(|s| s.user_id == user_id)
            .map(|s| s.clone())
            .collect();
        Ok(sessions)
    }
}
