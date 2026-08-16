use anyhow::Error;

/// `AppEvent` enum represents all the application events/messages
/// used for async communication between the main terminal/rendering loop
/// and any async task that is offloaded to another thread -> I/O task, network calls etc.
#[derive(Debug)]
pub enum AppEvent {
    Config(ConfigEvent),
    Agent(AgentServiceEvent),
}

/// `ConfigEvent` enum represents config specific events supported by our application
#[derive(Debug)]
pub enum ConfigEvent {
    ConfigPersisted,
    Error(Error),
}

/// `AgentServiceEvent` enum represents specific events related to the communication with AI Agents
#[derive(Debug)]
pub enum AgentServiceEvent {
    AgentResponse(String),
    Error(Error),
}
