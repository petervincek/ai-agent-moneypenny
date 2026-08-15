use std::{
    ops::ControlFlow,
    sync::{Arc, Mutex},
};

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    widgets::Paragraph,
};
use rig_core::completion::CompletionModel;
use tracing::{debug, error};

use crate::{
    core::{build_info::display_app_version, event_bus::EventBus},
    model::ai::{
        context::{ChatMessage, Role},
        session_repo::SessionRepository,
    },
    service::ai_service::AgentService,
    tui::{
        components::{
            chat_panel::ChatPanelState, notification_panel::NotificationPanel,
            spinner::SpinnerState, text_input::TextInput,
        },
        event::events::AppEvent,
        pages::{
            chat::{Chat, ChatState},
            common::EventHandler,
            help::{Help, HelpState},
        },
        service::ai_service::AiService,
    },
};

/// `AppPage` enum represents all the application state (pages)
/// that can be rendered and are supported, idea is to use this as
/// a way to navigate between different TUI pages and features
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AppPage {
    SessionList, // state dedicated to list existing sessions and create/start new one
    Chat,        // state dedicated to show chat interaction between the AI Agent and the client
    Help { navigated_from_page: Box<AppPage> }, // state dedicated to show the help page with helpful instructions and key bindings etc.
}

/// `Quit` is just simple enum used for signalling the total quit of the application
#[derive(Debug, PartialEq, Eq)]
pub enum AppExit {
    Quit,
    Restart,
    KeepRunning,
}

/// `Handler` is the main application handler data structure that is responsible for:
/// - creating the TUI pages, backend services, TUI components and layouts and wiring them together
/// - exposing functionality to render the TUI pages and components and managing the application state
/// - exposing functionality to delegate and handle terminal events (key events etc.)
/// - exposing functionality to delegate and handle custom events from backend services
pub struct Handler<C, R>
where
    C: CompletionModel + Send + Sync + 'static,
    R: SessionRepository + 'static,
{
    // references to other services
    event_bus: EventBus<AppEvent>,
    // inner state of the app
    current_page: AppPage,
    is_notification_panel_visible: bool,
    app_version_label: String,
    // pages state/widgets
    chat_state: ChatState<C, R>,
    help_state: HelpState,
    notification_panel: Arc<Mutex<NotificationPanel>>,
}

impl<C, R> Handler<C, R>
where
    C: CompletionModel + Send + Sync + 'static,
    R: SessionRepository + 'static,
{
    pub async fn new(agent_service: Arc<AgentService<C, R>>) -> Result<Self> {
        let event_bus = EventBus::<AppEvent>::new();
        let (ai_service_sender, register_event_handler_ai_service) = event_bus.create_channel();
        let ai_service = Arc::new(AiService::new(agent_service, ai_service_sender));

        // TODO: improve on this
        let chat_panel_state = Arc::new(Mutex::new(ChatPanelState::new()));
        let spinner_state = Arc::new(Mutex::new(SpinnerState::new()));
        register_event_handler_ai_service(Box::new({
            let chat_panel_state = Arc::clone(&chat_panel_state);
            let spinner_state = Arc::clone(&spinner_state);
            move |agent_response_message| {
                debug!("Handling agent response message: {agent_response_message:?}");
                match agent_response_message {
                    AppEvent::Agent(
                        crate::tui::event::events::AgentServiceEvent::AgentResponse(message),
                    ) => {
                        // TODO: improve on this we are hardcoding the Role here
                        spinner_state.lock().unwrap().set_loading(false);
                        let mut chat_panel_state = chat_panel_state.lock().unwrap();
                        // TODO: this is adding just the last assistence message, not the previous user prompt (this is still missing)
                        chat_panel_state
                            .add_chat_message(ChatMessage::new(Role::Assistant, message));
                    }
                    AppEvent::Agent(crate::tui::event::events::AgentServiceEvent::Error(error)) => {
                        error!("Reveived error from agent service event: {error}");
                        spinner_state.lock().unwrap().set_loading(false);
                    }
                    _ => {}
                }
                Ok(())
            }
        }));
        /*
                        chat_panel_state.add_chat_messages(&mut vec![
            // System setup
            ChatMessage::new(
                Role::System,
                "You are an expert AI software architect and system design assistant. You have access to code navigation, search, and terminal execution tools.".to_string()
            ),

            // Turn 1: Initial user request
            ChatMessage::new(
                Role::User,
                "I'm hitting a deadlock issue in our async Rust engine when handling high-concurrency websocket streams. Can you analyze the system flow and propose a fix?".to_string()
            ),

            // Turn 1: Assistant thinking + initial tool call proposal
            ChatMessage::new(
                Role::Assistant,
                "I'll help debug that. Deadlocks in async Rust often stem from holding `std::sync::MutexGuard` locks across `.await` points or cyclical channel dependencies. Let me search the workspace for your websocket handler implementation.".to_string()
            ),

            // Turn 1: Tool execution mock
            ChatMessage::new(
                Role::Tool,
                "Tool Call: workspace_search(query: 'async fn handle_ws_stream')\n\nFound 1 match in src/network/ws.rs:\n\n124: pub async fn handle_ws_stream(mut stream: WebSocketStream) -> Result<()> {\n125:     let state = CLIENT_STATE.lock().unwrap();\n126:     let data = fetch_remote_metrics().await?;\n127:     state.update(data);\n128:     Ok(())\n129: }".to_string()
            ),

            // Turn 2: Assistant identifying the bug
            ChatMessage::new(
                Role::Assistant,
                "I found the issue in `src/network/ws.rs`. Line 125 acquires a synchronous `std::sync::MutexGuard` (`CLIENT_STATE.lock().unwrap()`), which is held while awaiting `fetch_remote_metrics()`. If another task yields on the same thread, it will deadlock.\n\nHere are two ways to fix this:\n\n1. **Drop the lock before `.await`**\n2. **Switch to `tokio::sync::Mutex`**".to_string()
            ),

            // Turn 2: User asking for the code fix
            ChatMessage::new(
                Role::User,
                "Show me how option 1 would look in code.".to_string()
            ),

            // Turn 2: Assistant providing code snippet
            ChatMessage::new(
                Role::Assistant,
                "Here is the refactored implementation keeping lock contention to a minimum:\n\n```rust\npub async fn handle_ws_stream(mut stream: WebSocketStream) -> Result<()> {\n    // 1. Fetch remote data first without holding any locks\n    let data = fetch_remote_metrics().await?;\n\n    // 2. Scope the lock so it releases before any potential future await points\n    {\n        let mut state = CLIENT_STATE.lock().unwrap();\n        state.update(data);\n    }\n\n    Ok(())\n}\n```".to_string()
            ),

            // Turn 3: User running validation
            ChatMessage::new(
                Role::User,
                "Can you trigger the local test suite to verify no race conditions remain?".to_string()
            ),

            // Turn 3: Tool execution mock for test runner
            ChatMessage::new(
                Role::Tool,
                "Tool Call: run_command(cmd: 'cargo test network::ws::tests -- --nocapture')\n\nrunning 3 tests\ntest network::ws::tests::test_concurrent_streams ... ok\ntest network::ws::tests::test_socket_cleanup ... ok\ntest network::ws::tests::test_reconnection_backoff ... ok\n\ntest result: ok. 3 passed; 0 failed; 0 ignored; 0 measured".to_string()
            ),

            // Turn 3: Final Assistant confirmation
            ChatMessage::new(
                Role::Assistant,
                "All 3 integration tests passed! The lock duration has been reduced from ~45ms down to microsecond scope, resolving the deadlock.".to_string()
            ),
        ]);

        */
        let text_input = TextInput::new("".to_string()).label("Prompt".to_string());
        let chat_state = ChatState::new(
            ai_service.clone(),
            String::from("AI Agent"),
            chat_panel_state,
            spinner_state,
            text_input,
        );
        let notification_panel = Arc::new(Mutex::new(NotificationPanel::new(60)));

        Ok(Self {
            event_bus,
            current_page: AppPage::Chat,
            is_notification_panel_visible: true,
            app_version_label: display_app_version(),
            chat_state: chat_state,
            help_state: HelpState::default(),
            notification_panel,
        })
    }

    /// `render_app` will be responsible for rendering the actual application state according to data
    /// and the state of navigation of this handler instance
    pub fn render_app(&mut self, f: &mut Frame<'_>) {
        // let's prepare the main layout of the app
        // we will have place for header, footer, notification panel and the dynamic page that will be rendered based
        // on the state of navigation
        let main_area = f.area();

        // create the dynamic layout
        let (first_column_area, notification_panel_area) = {
            if self.is_notification_panel_visible {
                // in this case we need 2 columns layout
                let horizontal_layout =
                    Layout::horizontal([Constraint::Fill(4), Constraint::Fill(1)]);
                let [first_column, second_column] = main_area.layout(&horizontal_layout);
                (first_column, Some(second_column))
            } else {
                // in this case we need just one column layout, which is equel to main_area
                (main_area, None)
            }
        };

        // prepare the layout for the dynamic content and small footer section
        let vertical_layout = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]);
        let [dynamic_content_area, footer_area] = first_column_area.layout(&vertical_layout);

        // render the header
        let app_version = &self.app_version_label;
        let app_version_widget = Paragraph::new(format!("app version: {app_version}"));
        f.render_widget(app_version_widget, footer_area);

        // common event controls
        // let mut event_controls = Vec::new();
        // event_controls.push((
        //     Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL)),
        //     String::from("Quit app"),
        // ));
        // event_controls.push((
        //     Event::Key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL)),
        //     String::from("Toggle Notification Panel"),
        // ));
        // event_controls.push((
        //     Event::Key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL)),
        //     String::from("Toggle Active Board"),
        // ));

        // render the dynamic content
        match &self.current_page {
            AppPage::SessionList => {
                let session_list_paragraph = Paragraph::new("Session List placeholder");
                f.render_widget(session_list_paragraph, dynamic_content_area);
            }
            AppPage::Chat => {
                // TODO: improve on this, this is just an example
                let chat = Chat::new();
                f.render_stateful_widget(chat, dynamic_content_area, &mut self.chat_state);
            }
            AppPage::Help {
                navigated_from_page: _,
            } => {
                // TODO: implement the rendering of the Help page
                let help = Help::default();
                f.render_stateful_widget(help, dynamic_content_area, &mut self.help_state);
            }
        }

        // render the optional notification panel
        if let Some(notification_panel_area) = notification_panel_area {
            let notification_panel = &mut *self.notification_panel.lock().unwrap();
            f.render_widget(notification_panel, notification_panel_area);
        }
    }

    /// terminal input events handler for all the key and mouse events coming from terminal interaction
    /// handler will handle the event according to the current application state (which page and state the app
    /// currently is in)
    pub fn handle_term_events(&mut self) -> Result<AppExit> {
        // check for requested restart
        // {
        //     let config_service = self.config_service.lock().unwrap();
        //     if config_service.requested_restart() {
        //         return Ok(AppExit::Restart);
        //     }
        // }
        // pool for event every 100ms
        if event::poll(std::time::Duration::from_millis(100))? {
            let current_event = event::read()?;
            // handle just key events
            if let Event::Key(key_event) = current_event {
                let key_code = key_event.code;
                let key_modifiers = key_event.modifiers;
                debug!("Handling delegation of {key_code}, {key_modifiers}");
                // general logic for handling key events regardles the page
                match (key_event.code, key_event.modifiers) {
                    (KeyCode::Char('q'), KeyModifiers::CONTROL) => return Ok(AppExit::Quit),
                    (KeyCode::Char('h'), KeyModifiers::CONTROL) => {
                        // toggle the Help Page
                        if let AppPage::Help {
                            navigated_from_page,
                        } = &self.current_page
                        {
                            // if we are on the help page, go back to the page we navigated to the help page in the first place
                            self.current_page = *navigated_from_page.clone();
                        } else {
                            // outerwise go to the help page
                            let current_page = &self.current_page;
                            match current_page {
                                AppPage::Chat => {
                                    // prepare the help_state with helpful information on how to navigate on the 'Chat' page
                                    self.help_state.preset_with(
                                        format!("Help page for: {current_page:?}"),
                                        String::from("Chat page is the core page responsible for the communication with the AI agent. It offers client's prompt input for a user to submit the questions, prompts and commands. ",),
                                        self.chat_state.get_event_controls(),
                                    );
                                }
                                AppPage::SessionList => {}
                                AppPage::Help {
                                    navigated_from_page: _,
                                } => {}
                            }
                            self.current_page = AppPage::Help {
                                navigated_from_page: Box::new(self.current_page.clone()),
                            }
                        }
                    }
                    (KeyCode::Char('w'), KeyModifiers::CONTROL) => {
                        // toggle the notification panel on and off
                        self.is_notification_panel_visible = !self.is_notification_panel_visible;
                    }
                    // any other event pass/delegate to the page/widget handlers
                    _ => {
                        debug!("Handling delegation ...");
                        match &self.current_page {
                            AppPage::Chat => {
                                let chat_state = &mut self.chat_state;
                                let result = chat_state.handle_event(current_event)?;
                                if let ControlFlow::Break(_) = result {
                                    return Ok(AppExit::Restart);
                                }
                            }
                            AppPage::SessionList => {}
                            AppPage::Help {
                                navigated_from_page: _,
                            } => {
                                // TODO: implement the handling of the Help page
                            }
                        }
                    }
                }
            }
        }
        Ok(AppExit::KeepRunning)
    }

    /// reads and dispatches all the received events to their registered handlers
    pub fn handle_bus_events(&self) {
        self.event_bus.try_process();
    }
}
