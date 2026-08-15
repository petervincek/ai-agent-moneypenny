use std::sync::Arc;

use rig_core::completion::CompletionModel;
use tokio::{sync::mpsc::Sender, task::JoinHandle};
use tracing::{debug, error};

use crate::{
    model::ai::session_repo::{SessionId, SessionRepository},
    service::ai_service::AgentService,
    tui::event::events::{AgentServiceEvent, AppEvent},
};

/// `AiService` represents the async type of service for TUI needs
/// it encapsulates the `AgentService` and acts as an asynchronous wrapper around it
/// sender `Sender<AppEvent>` is used as a asynchronous communication channel to get the
/// result of operation back to TUI
pub struct AiService<C, R: SessionRepository> {
    agent_service: Arc<AgentService<C, R>>,
    sender: Sender<AppEvent>,
}

impl<C, R> AiService<C, R>
where
    C: CompletionModel + Send + Sync + 'static,
    R: SessionRepository + 'static,
{
    pub fn new(agent_service: Arc<AgentService<C, R>>, sender: Sender<AppEvent>) -> Self {
        Self {
            agent_service,
            sender,
        }
    }

    pub fn send_message(&self, session_id: &SessionId, message: String) -> JoinHandle<()> {
        let agent_service = self.agent_service.clone();
        let sender = self.sender.clone();
        let session_id = session_id.clone();

        // all this is running in different thread than the caller's of this method/function
        tokio::spawn(async move {
            let result = agent_service.send_message(&session_id, &message).await;
            match result {
                Ok(agent_response) => {
                    match sender
                        .send(AppEvent::Agent(AgentServiceEvent::AgentResponse(
                            agent_response,
                        )))
                        .await
                    {
                        Ok(_) => {
                            debug!(
                                "Event signaling successful response from AI Agent was sent through event bus"
                            );
                        }
                        Err(error) => {
                            error!(
                                "Failure sending event about response from AI Agent, error: {error}"
                            );
                        }
                    }
                }
                Err(error) => {
                    match sender
                        .send(AppEvent::Agent(AgentServiceEvent::Error(error)))
                        .await
                    {
                        Ok(_) => {
                            debug!(
                                "Event signalling failure while sending message to AI Agent was sent through event bus"
                            );
                        }
                        Err(error) => {
                            error!(
                                "Failure sending event about failure for sending message to AI Agent, error: {error}"
                            );
                        }
                    };
                }
            }
        })
    }
}
