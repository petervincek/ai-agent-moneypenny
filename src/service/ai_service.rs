use std::{collections::HashMap, sync::Arc};

use anyhow::Result;
use futures::StreamExt;
use rig_core::{
    completion::{AssistantContent, CompletionModel, GetTokenUsage, ToolDefinition},
    message::Message,
    streaming::{StreamedAssistantContent, ToolCallDeltaContent},
};
use tracing::debug;

use crate::{
    model::ai::{
        session_manager::{RigChatSession, SessionManager},
        session_repo::{SessionId, SessionRepository},
    },
    tool::tool_service::ToolService,
};

pub type ToolName = String;

pub struct Tool {
    pub tool_name: ToolName,
    pub tool_definition: ToolDefinition,
    pub tool_service: Box<dyn ToolService>,
}

impl Tool {
    pub fn new(
        tool_name: ToolName,
        tool_service: Box<dyn ToolService>,
        description: String,
        params: serde_json::Value,
    ) -> Self {
        Self {
            tool_name: tool_name.clone(),
            tool_definition: ToolDefinition {
                name: tool_name,
                description,
                parameters: params,
            },
            tool_service,
        }
    }
}

/// `AgentService` represents struct that encapsulates specific LLM model in order to build AI Agent
/// model is swappable
pub struct AgentService<C, R: SessionRepository> {
    agent: C, // provider-agnostic chat interface (specific implementation can be: OpenAI, Anthropic, Gemini, Olama ...)
    session_manager: Arc<SessionManager<R>>,
    tools: HashMap<ToolName, Tool>,
}

impl<C, R> AgentService<C, R>
where
    C: CompletionModel + Send + Sync,
    R: SessionRepository,
{
    pub fn new(agent: C, session_manager: Arc<SessionManager<R>>) -> Self {
        Self {
            agent,
            session_manager,
            tools: HashMap::new(),
        }
    }

    pub fn register_tool(&mut self, tool: Tool) -> &Self {
        self.tools.insert(tool.tool_name.clone(), tool);
        self
    }

    pub fn register_tools<T>(&mut self, tools: T) -> &Self
    where
        T: IntoIterator<Item = Tool>,
    {
        for tool in tools {
            self.register_tool(tool);
        }
        self
    }

    /// `send_message` represents standard (non-streaming) multi-turn execution
    pub async fn send_message(&self, session_id: &SessionId, user_prompt: &str) -> Result<String> {
        // maintain the context/conversational history,
        // get the history in order to provide context, past conversational history to the AI Agent
        let mut chat_session = self
            .session_manager
            .get(session_id)
            .await?
            .unwrap_or(RigChatSession::default());
        let history = chat_session.history.clone();

        // now call the provider-agnostic agent
        let response = self
            .agent
            .completion_request(user_prompt)
            .messages(history)
            .tools(
                self.tools
                    .values()
                    .map(|tool| tool.tool_definition.clone())
                    .collect(),
            )
            .send()
            .await?;

        let response_text = response
            .choice
            .iter()
            .filter_map(|content| match content {
                AssistantContent::Text(text) => Some(text.text().to_string()),
                AssistantContent::Reasoning(reasoning) => Some(reasoning.display_text()),
                AssistantContent::ToolCall(tool_call) => {
                    debug!("Received a request to make a tool call");
                    // TODO: execute the reuqested tool call
                    let rig_core::message::ToolCall {
                        id: _,
                        call_id: _,
                        function,
                        signature: _,
                        additional_params: _,
                    } = tool_call;
                    let rig_core::message::ToolFunction {
                        name: tool_name,
                        arguments,
                    } = function;
                    debug!("Trying to make a call to tool: {tool_name}, with args: {arguments}");
                    // execute the tool and get back the response
                    if let Some(tool) = self.tools.get(tool_name) {
                        let result = tool.tool_service.execute(arguments);
                        debug!("result from tool: {result:?}");
                        return match result {
                            Ok(result) => Some(result),
                            Err(_error) => None, // TODO: what should be the response to LLM back in case of error from the tool
                        };
                    } else {
                        // TODO: what to do in case there is no such tool to solve the problem
                        None
                    }
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");

        // maintain the context/conversational history,
        // save the history in order to provide context, past conversational history to the AI Agent
        chat_session.add_user_message(user_prompt);
        chat_session.add_assistant_message(&response_text);
        let _saved_chat_session = self.session_manager.save(session_id, chat_session).await?;

        debug!("Returning response text: {response_text}");
        Ok(response_text)
    }

    pub async fn stream_message<S>(
        &self,
        session_id: &SessionId,
        user_prompt: &str,
        mut on_chunk: impl FnMut(&str),
    ) -> Result<String>
    where
        C: CompletionModel<StreamingResponse = S>,
        S: Clone + Unpin + GetTokenUsage + Send,
    {
        // maintain the context/conversational history,
        // get the history in order to provide context, past conversational history to the AI Agent
        let mut chat_session = self
            .session_manager
            .get(session_id)
            .await?
            .unwrap_or(RigChatSession::default());
        let history = chat_session.history.clone();

        // now call the provider-agnostic agent
        let mut streaming_completion_response = self
            .agent
            .completion_request(user_prompt)
            .messages(history)
            .stream()
            .await?;

        let mut full_response_text = String::new();

        // process incoming stream events
        while let Some(item_result) = streaming_completion_response.next().await {
            let item = item_result.map_err(|err| anyhow::anyhow!("Streaming failure: {err}"))?;
            match item {
                StreamedAssistantContent::Text(text) => {
                    let chunk = text.text();
                    on_chunk(chunk);
                    full_response_text.push_str(chunk);
                }
                StreamedAssistantContent::ReasoningDelta { reasoning, .. } => {
                    on_chunk(&reasoning);
                    full_response_text.push_str(&reasoning);
                }
                StreamedAssistantContent::Reasoning(reasoning) => {
                    let chunk = reasoning.display_text();
                    on_chunk(&chunk);
                    full_response_text.push_str(&chunk);
                }
                StreamedAssistantContent::ToolCall {
                    tool_call,
                    internal_call_id,
                } => {
                    let chunk = format!(
                        "[tool call: {} id={}]",
                        tool_call.function.name, internal_call_id
                    );
                    on_chunk(&chunk);
                    full_response_text.push_str(&chunk);
                }
                StreamedAssistantContent::ToolCallDelta {
                    id,
                    internal_call_id,
                    content,
                } => {
                    let chunk = match content {
                        ToolCallDeltaContent::Name(name) => {
                            format!("[tool call name: {name} id={internal_call_id}]")
                        }
                        ToolCallDeltaContent::Delta(delta) => {
                            format!("[tool delta {id}/{internal_call_id}: {delta}]")
                        }
                    };
                    on_chunk(&chunk);
                    full_response_text.push_str(&chunk);
                }
                StreamedAssistantContent::Final(response) => {
                    let _final_response_object = Some(response);
                }
                StreamedAssistantContent::Unknown(value) => {
                    let chunk = format!("[unknown event: {value}]");
                    on_chunk(&chunk);
                    full_response_text.push_str(&chunk);
                }
            }
        }

        // maintain the context/conversational history,
        // save the history in order to provide context, past conversational history to the AI Agent
        chat_session.add_user_message(user_prompt);
        chat_session.add_assistant_message(&full_response_text);
        let _saved_chat_session = self.session_manager.save(session_id, chat_session).await?;

        Ok(full_response_text)
    }

    /// access snapshot of current conversation history
    pub async fn get_history(&self, session_id: &SessionId) -> Vec<Message> {
        self.session_manager
            .get(session_id)
            .await
            .unwrap_or(Some(RigChatSession::default()))
            .unwrap_or_default()
            .history
            .clone()
    }
}
