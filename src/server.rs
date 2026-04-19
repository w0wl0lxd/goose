//! HTTP/WebSocket server for Goose

use std::net::SocketAddr;
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State, WebSocketUpgrade},
    response::{IntoResponse, Response, Sse},
    routing::{delete, get, post},
};
use futures::StreamExt;
use serde_json::json;
use tokio::sync::RwLock;
use tower_http::{
    compression::CompressionLayer,
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use uuid::Uuid;

use crate::{
    Goose,
    agent::{Agent, StreamEvent},
    config::{Config, ServerConfig},
    error::{Error, Result},
    messaging::*,
    session::{Session, SessionManager, SessionStatus},
};

/// HTTP server state
pub struct ServerState {
    /// The Goose instance
    pub goose: Arc<RwLock<Goose>>,

    /// Server configuration
    pub config: Arc<ServerConfig>,
}

/// Goose HTTP server
pub struct Server {
    goose: Arc<RwLock<Goose>>,
    config: Arc<Config>,
    router: Router,
}

impl Server {
    /// Create a new server
    pub fn new(goose: Goose, config: Config) -> Result<Self> {
        let goose = Arc::new(RwLock::new(goose));
        let config = Arc::new(config);

        let state = Arc::new(ServerState {
            goose: goose.clone(),
            config: Arc::new(config.server.clone()),
        });

        let router = Self::build_router(state);

        Ok(Self {
            goose,
            config,
            router,
        })
    }

    /// Build the router with all routes
    fn build_router(state: Arc<ServerState>) -> Router {
        Router::new()
            // Health check
            .route("/health", get(health_handler))
            // Session management
            .route(
                "/sessions",
                post(create_session_handler).get(list_sessions_handler),
            )
            .route(
                "/sessions/:id",
                get(get_session_handler).delete(delete_session_handler),
            )
            // Messaging
            .route("/messages", post(send_message_handler))
            // WebSocket
            .route("/ws/:session_id", get(websocket_handler))
            // State
            .with_state(state)
            // Middleware
            .layer(TraceLayer::new_for_http())
            .layer(CompressionLayer::new())
            .layer(
                CorsLayer::new()
                    .allow_origin(Any)
                    .allow_methods(Any)
                    .allow_headers(Any),
            )
    }

    /// Run the server
    pub async fn run(self) -> Result<()> {
        let addr = SocketAddr::from((
            self.config
                .server
                .bind
                .parse::<std::net::IpAddr>()
                .map_err(|e| Error::config(format!("Invalid bind address: {e}")))?,
            self.config.server.port,
        ));

        tracing::info!("Starting Goose server on {}", addr);

        let listener = tokio::net::TcpListener::bind(&addr)
            .await
            .map_err(|e| Error::network(format!("Failed to bind: {e}")))?;

        axum::serve(listener, self.router)
            .await
            .map_err(|e| Error::network(format!("Server error: {e}")))?;

        Ok(())
    }
}

/// Health check handler
async fn health_handler(State(state): State<Arc<ServerState>>) -> impl IntoResponse {
    let goose = state.goose.read().await;
    let session_count = goose.session_manager().count();

    Json(json!({
        "status": "healthy",
        "sessions": session_count,
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

/// Create session handler
async fn create_session_handler(
    State(state): State<Arc<ServerState>>,
    Json(req): Json<CreateSessionRequest>,
) -> Result<impl IntoResponse> {
    // Generate a user ID for this request (in production, this comes from auth)
    let user_id = Uuid::new_v4();

    let goose = state.goose.read().await;

    let params = crate::SessionParams {
        user_id,
        title: req.title,
        working_dir: req.working_dir,
        extensions: req.extensions,
        provider: req.provider,
        model: req.model,
    };

    let session = goose.start_session(params).await?;

    let response = CreateSessionResponse {
        id: session.id,
        title: session.title,
        created_at: session.created_at,
    };

    Ok((axum::http::StatusCode::CREATED, Json(response)))
}

/// List sessions handler
async fn list_sessions_handler(State(state): State<Arc<ServerState>>) -> Result<impl IntoResponse> {
    let goose = state.goose.read().await;

    // In production, filter by authenticated user
    // For now, return all sessions
    let sessions: Vec<Session> = vec![]; // TODO: Implement session listing

    Ok(Json(json!({
        "sessions": sessions,
    })))
}

/// Get session handler
async fn get_session_handler(
    State(state): State<Arc<ServerState>>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse> {
    let goose = state.goose.read().await;
    let session = goose.session_manager().get(id)?;

    Ok(Json(session))
}

/// Delete session handler
async fn delete_session_handler(
    State(state): State<Arc<ServerState>>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse> {
    let goose = state.goose.read().await;
    goose.session_manager().delete(id)?;

    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// Send message handler (non-streaming)
async fn send_message_handler(
    State(state): State<Arc<ServerState>>,
    Json(req): Json<SendMessageRequest>,
) -> Result<impl IntoResponse> {
    let mut goose = state.goose.write().await;

    // Get session
    let mut session = goose.session_manager().get(req.session_id)?;

    // Update activity
    goose.session_manager().touch(session.id)?;
    goose
        .session_manager()
        .increment_message_count(session.id)?;

    // Build message
    let message = Message::text(MessageRole::User, req.content);

    // Process with agent
    let response = goose
        .agent()
        .process_message(&mut session, &message)
        .await?;

    // Update session
    goose.session_manager().update(session)?;

    let response = SendMessageResponse {
        id: Uuid::new_v4(),
        content: response.content,
        tool_calls: if response.tool_calls.is_empty() {
            None
        } else {
            Some(response.tool_calls)
        },
        tool_results: if response.tool_results.is_empty() {
            None
        } else {
            Some(response.tool_results)
        },
    };

    Ok(Json(response))
}

/// WebSocket handler
async fn websocket_handler(
    State(state): State<Arc<ServerState>>,
    Path(session_id): Path<Uuid>,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |socket| handle_websocket(socket, state, session_id))
}

/// Handle WebSocket connection
async fn handle_websocket(
    mut socket: axum::extract::ws::WebSocket,
    state: Arc<ServerState>,
    session_id: Uuid,
) {
    use axum::extract::ws::Message as WsMessage;

    tracing::info!("WebSocket connected for session {}", session_id);

    // Send initial confirmation
    let confirm = WebSocketMessage::Done;
    let _ = socket
        .send(WsMessage::Text(
            serde_json::to_string(&confirm)
                .unwrap_or_else(|_| "{}".to_string())
                .into(),
        ))
        .await;

    // Handle messages
    while let Some(msg) = socket.recv().await {
        match msg {
            Ok(WsMessage::Text(text)) => {
                // Parse client message
                match serde_json::from_str::<WebSocketMessage>(&text) {
                    Ok(WebSocketMessage::UserMessage {
                        content,
                        attachments,
                    }) => {
                        // Process message
                        let goose = state.goose.write().await;

                        if let Ok(mut session) = goose.session_manager().get(session_id) {
                            let message = crate::messaging::Message::text(
                                crate::messaging::MessageRole::User,
                                content.clone(),
                            );

                            // Stream response chunks
                            match goose.agent().stream_message(&session, &message).await {
                                Ok(mut stream) => {
                                    while let Some(Ok(event)) = stream.next().await {
                                        let ws_msg = match event {
                                            StreamEvent::Content { text } => {
                                                WebSocketMessage::AssistantChunk { chunk: text }
                                            }
                                            StreamEvent::ToolCallStarted { call } => {
                                                WebSocketMessage::ToolCall { call }
                                            }
                                            StreamEvent::ToolCallCompleted { result } => {
                                                WebSocketMessage::ToolResult { result }
                                            }
                                            StreamEvent::Done => WebSocketMessage::Done,
                                            StreamEvent::Error { message } => {
                                                WebSocketMessage::Error { message }
                                            }
                                        };

                                        let _ = socket
                                            .send(WsMessage::Text(
                                                serde_json::to_string(&ws_msg)
                                                    .unwrap_or_else(|_| "{}".to_string())
                                                    .into(),
                                            ))
                                            .await;
                                    }
                                }
                                Err(e) => {
                                    let error = WebSocketMessage::Error {
                                        message: e.to_string(),
                                    };
                                    let _ = socket
                                        .send(WsMessage::Text(
                                            serde_json::to_string(&error)
                                                .unwrap_or_else(|_| "{}".to_string())
                                                .into(),
                                        ))
                                        .await;
                                }
                            }
                        }
                    }
                    Ok(WebSocketMessage::Ping) => {
                        let pong = WebSocketMessage::Pong;
                        let _ = socket
                            .send(WsMessage::Text(
                                serde_json::to_string(&pong)
                                    .unwrap_or_else(|_| "{}".to_string())
                                    .into(),
                            ))
                            .await;
                    }
                    Err(e) => {
                        tracing::warn!("Failed to parse WebSocket message: {}", e);
                        let error = WebSocketMessage::Error {
                            message: "Invalid message format".to_string(),
                        };
                        let _ = socket
                            .send(WsMessage::Text(
                                serde_json::to_string(&error)
                                    .unwrap_or_else(|_| "{}".to_string())
                                    .into(),
                            ))
                            .await;
                    }
                    _ => {}
                }
            }
            Ok(WsMessage::Close(_)) => {
                tracing::info!("WebSocket closed for session {}", session_id);
                break;
            }
            Err(e) => {
                tracing::warn!("WebSocket error: {}", e);
                break;
            }
            _ => {}
        }
    }
}

/// Convert internal errors to HTTP responses
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, error_message) = match &self {
            Error::Config(_) => (axum::http::StatusCode::BAD_REQUEST, self.to_string()),
            Error::Session(_) => (axum::http::StatusCode::NOT_FOUND, self.to_string()),
            Error::Agent(_) => (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                self.to_string(),
            ),
            Error::Extension(_) => (axum::http::StatusCode::BAD_REQUEST, self.to_string()),
            Error::Sandbox(_) => (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                self.to_string(),
            ),
            Error::Network(_) => (axum::http::StatusCode::BAD_GATEWAY, self.to_string()),
            Error::Provider { .. } => (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                self.to_string(),
            ),
            Error::Tool(_) => (axum::http::StatusCode::BAD_REQUEST, self.to_string()),
            Error::Io(_) => (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                self.to_string(),
            ),
            Error::Serialization(_) => (axum::http::StatusCode::BAD_REQUEST, self.to_string()),
            Error::Http(_) => (axum::http::StatusCode::BAD_GATEWAY, self.to_string()),
            Error::Internal(_) => (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                self.to_string(),
            ),
        };

        let body = Json(json!({
            "error": error_message,
        }));

        (status, body).into_response()
    }
}
