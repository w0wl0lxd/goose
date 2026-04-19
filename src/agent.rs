//! Core agent implementation

use std::sync::Arc;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::extensions::ExtensionManager;
use crate::messaging::{Message, MessageRole, ToolCall, ToolResult};
use crate::session::Session;

/// The core Goose agent that handles conversations and tool execution
pub struct Agent {
    config: Arc<Config>,
    extension_manager: Arc<ExtensionManager>,
}

impl Agent {
    /// Create a new agent
    pub fn new(config: Arc<Config>) -> Result<Self> {
        let extension_manager = Arc::new(ExtensionManager::new(config.clone())?);

        Ok(Self {
            config,
            extension_manager,
        })
    }

    /// Initialize the agent for a session
    pub async fn init_session(&self, session: &Session) -> Result<()> {
        // Initialize extensions for this session
        for extension_name in &session.extensions {
            self.extension_manager
                .init_extension(extension_name, session.id)
                .await?;
        }

        tracing::info!("Initialized agent for session {}", session.id);
        Ok(())
    }

    /// Process a message and generate a response
    pub async fn process_message(
        &self,
        session: &mut Session,
        message: &Message,
    ) -> Result<AgentResponse> {
        // Update session activity
        session.message_count += 1;
        session.last_activity = chrono::Utc::now();

        // Build conversation context
        let context = self.build_context(session, message).await?;

        // Call LLM with context
        let llm_response = self.call_llm(&context).await?;

        // Parse response for tool calls
        let (content, tool_calls) = self.parse_response(&llm_response)?;

        // Execute tool calls if any
        let tool_results = if !tool_calls.is_empty() {
            self.execute_tool_calls(session.id, &tool_calls).await?
        } else {
            vec![]
        };

        // Build response
        let response = AgentResponse {
            content,
            tool_calls,
            tool_results,
        };

        Ok(response)
    }

    /// Build conversation context for LLM
    async fn build_context(
        &self,
        _session: &Session,
        _message: &Message,
    ) -> Result<ConversationContext> {
        // TODO: Implement context building with message history
        // This would include:
        // - System prompt
        // - Available tools descriptions
        // - Recent conversation history
        // - Current message

        Ok(ConversationContext {
            system_prompt: self.build_system_prompt().await?,
            messages: vec![],
            tools: self.extension_manager.get_tool_descriptions().await?,
        })
    }

    /// Build the system prompt
    async fn build_system_prompt(&self) -> Result<String> {
        let prompt = r#"You are VetAnvil AI, an assistant for military veterans transitioning to civilian careers.

Your capabilities include:
- Accessing and analyzing user documents (DD-214, resumes, certificates)
- Searching and matching with civilian jobs
- Managing user profiles and skills
- Answering questions about VA benefits and the transition process

When using tools:
- Explain what you're doing before calling a tool
- Wait for tool results before continuing
- Provide helpful context about the results

Always be respectful of military service and understanding of the challenges of career transition."#;

        Ok(prompt.to_string())
    }

    /// Call the LLM provider
    async fn call_llm(&self, context: &ConversationContext) -> Result<String> {
        match self.config.provider.name.as_str() {
            "anthropic" => self.call_anthropic(context).await,
            "openai" => self.call_openai(context).await,
            _ => Err(Error::provider(
                &self.config.provider.name,
                "Unsupported provider",
            )),
        }
    }

    /// Call Anthropic Claude
    ///
    /// TODO: the previous implementation hand-rolled an HTTP client against the
    /// Anthropic REST API. It was removed along with the placeholder `anthropic`
    /// git dependency; reintroduce once we adopt an official SDK or the replacement
    /// in-house client. See crate CLAUDE.md.
    async fn call_anthropic(&self, _context: &ConversationContext) -> Result<String> {
        Err(Error::internal(
            "Anthropic provider not implemented: pending replacement SDK/client",
        ))
    }

    /// Call OpenAI
    #[allow(clippy::too_many_lines)]
    async fn call_openai(&self, context: &ConversationContext) -> Result<String> {
        use async_openai::{
            Client as OpenAIClient,
            config::OpenAIConfig,
            types::{
                ChatCompletionRequestAssistantMessage,
                ChatCompletionRequestAssistantMessageContent, ChatCompletionRequestMessage,
                ChatCompletionRequestSystemMessage, ChatCompletionRequestSystemMessageContent,
                ChatCompletionRequestUserMessage, ChatCompletionRequestUserMessageContent,
                ChatCompletionTool, ChatCompletionToolType, CreateChatCompletionRequestArgs,
                FunctionObject,
            },
        };

        let api_key = self
            .config
            .provider
            .api_key
            .as_ref()
            .ok_or_else(|| Error::provider("openai", "API key not configured"))?;

        let model = self.config.provider.model.as_deref().unwrap_or("gpt-4o");

        let config = OpenAIConfig::new().with_api_key(api_key);
        let client = OpenAIClient::with_config(config);

        // Convert messages
        let mut messages: Vec<ChatCompletionRequestMessage> = vec![
            ChatCompletionRequestSystemMessage {
                content: ChatCompletionRequestSystemMessageContent::Text(
                    context.system_prompt.clone(),
                ),
                name: None,
            }
            .into(),
        ];

        for msg in &context.messages {
            let role_msg: ChatCompletionRequestMessage = match msg.role {
                crate::messaging::MessageRole::User => ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(msg.text_content()),
                    name: None,
                }
                .into(),
                crate::messaging::MessageRole::Assistant =>
                {
                    #[allow(deprecated)]
                    ChatCompletionRequestAssistantMessage {
                        content: Some(ChatCompletionRequestAssistantMessageContent::Text(
                            msg.text_content(),
                        )),
                        refusal: None,
                        tool_calls: None,
                        name: None,
                        function_call: None,
                    }
                    .into()
                }
                _ => continue,
            };
            messages.push(role_msg);
        }

        // Build tools if available
        let tools: Vec<ChatCompletionTool> = context
            .tools
            .iter()
            .map(|t| ChatCompletionTool {
                r#type: ChatCompletionToolType::Function,
                function: FunctionObject {
                    name: t.name.clone(),
                    description: Some(t.description.clone()),
                    parameters: Some(t.parameters.clone()),
                    strict: None,
                },
            })
            .collect();

        let mut builder = CreateChatCompletionRequestArgs::default();
        builder.model(model).messages(messages).max_tokens(4096u32);
        if !tools.is_empty() {
            builder.tools(tools);
        }
        let request = builder
            .build()
            .map_err(|e| Error::provider("openai", format!("Failed to build request: {e}")))?;

        tracing::debug!("Sending request to OpenAI API");

        let response = client
            .chat()
            .create(request)
            .await
            .map_err(|e| Error::provider("openai", format!("API error: {e}")))?;

        let content = response
            .choices
            .first()
            .and_then(|c| c.message.content.clone())
            .ok_or_else(|| Error::provider("openai", "No response content"))?;

        tracing::info!("Received response from OpenAI ({} chars)", content.len());

        Ok(content)
    }

    /// Parse LLM response for content and tool calls
    fn parse_response(&self, response: &str) -> Result<(String, Vec<ToolCall>)> {
        // TODO: Implement proper parsing based on provider format
        // Anthropic and OpenAI have different formats for tool calls

        // For now, assume no tool calls
        Ok((response.to_string(), vec![]))
    }

    /// Execute tool calls
    async fn execute_tool_calls(
        &self,
        session_id: crate::session::SessionId,
        tool_calls: &[ToolCall],
    ) -> Result<Vec<ToolResult>> {
        let mut results = vec![];

        for call in tool_calls {
            match self.extension_manager.execute_tool(session_id, call).await {
                Ok(result) => results.push(result),
                Err(e) => results.push(ToolResult {
                    tool_call_id: call.id.clone(),
                    content: format!("Error: {}", e),
                    is_error: true,
                }),
            }
        }

        Ok(results)
    }

    /// Stream a response (for real-time updates)
    pub async fn stream_message(
        &self,
        _session: &Session,
        _message: &Message,
    ) -> Result<impl futures::Stream<Item = Result<StreamEvent>>> {
        // TODO: Implement streaming response
        use futures::stream;
        Ok(stream::empty())
    }

    /// Get the extension manager
    pub fn extension_manager(&self) -> &ExtensionManager {
        &self.extension_manager
    }
}

/// Response from the agent
#[derive(Debug, Clone)]
pub struct AgentResponse {
    /// Text content of the response
    pub content: String,

    /// Tool calls made during this response
    pub tool_calls: Vec<ToolCall>,

    /// Results from tool calls
    pub tool_results: Vec<ToolResult>,
}

/// Conversation context for LLM
#[derive(Debug)]
struct ConversationContext {
    /// System prompt
    pub system_prompt: String,

    /// Message history
    pub messages: Vec<Message>,

    /// Available tools
    pub tools: Vec<ToolDescription>,
}

/// Tool description for LLM
#[derive(Debug, Clone)]
pub struct ToolDescription {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

/// Streaming event types
#[derive(Debug, Clone)]
pub enum StreamEvent {
    /// Content chunk
    Content { text: String },

    /// Tool call started
    ToolCallStarted { call: ToolCall },

    /// Tool call completed
    ToolCallCompleted { result: ToolResult },

    /// Response complete
    Done,

    /// Error occurred
    Error { message: String },
}
