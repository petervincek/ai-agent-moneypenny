use std::{
    marker::PhantomData,
    ops::ControlFlow,
    sync::{Arc, Mutex},
};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Constraint, Layout},
    widgets::{Paragraph, StatefulWidget, Widget},
};
use rig_core::completion::CompletionModel;

use crate::{
    model::ai::{
        context::{ChatMessage, Role},
        session_repo::SessionRepository,
    },
    tui::{
        components::{
            chat_panel::{ChatPanel, ChatPanelState},
            spinner::{Spinner, SpinnerState},
            text_input::TextInput,
        },
        pages::common::{Center, EventHandler, include_delegated_event_controls},
        service::ai_service::AiService,
    },
};

pub enum ChatPageSection {
    Panel,
    Input,
}

pub struct ChatState<C, R: SessionRepository> {
    pub ai_service: Arc<AiService<C, R>>,
    pub title: String,
    pub chat_panel_state: Arc<Mutex<ChatPanelState>>,
    pub spinner_state: Arc<Mutex<SpinnerState>>,
    pub text_input: TextInput,
    pub current_page_section: ChatPageSection,
}

impl<C, R> ChatState<C, R>
where
    C: CompletionModel + Send + Sync + 'static,
    R: SessionRepository + 'static,
{
    pub fn new(
        ai_service: Arc<AiService<C, R>>,
        title: String,
        chat_panel_state: Arc<Mutex<ChatPanelState>>,
        spinner_state: Arc<Mutex<SpinnerState>>,
        text_input: TextInput,
    ) -> Self {
        Self {
            ai_service,
            title,
            chat_panel_state,
            spinner_state,
            text_input,
            current_page_section: ChatPageSection::Input, // by default start with the input, put focus there
        }
    }

    pub fn clear(&mut self) {
        self.title = String::from("");
        self.chat_panel_state = Arc::new(Mutex::new(ChatPanelState::new()));
        self.text_input.clear();
    }

    pub fn preset_with_chat_data(
        &mut self,
        title: String,
        chat_panel_state: Arc<Mutex<ChatPanelState>>,
    ) {
        self.title = title;
        self.chat_panel_state = chat_panel_state;
    }
}

pub struct Chat<C, R> {
    _marker: PhantomData<(C, R)>,
}

impl<C, R> Default for Chat<C, R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C, R> Chat<C, R> {
    pub fn new() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}

impl<C, R> EventHandler<(), ()> for ChatState<C, R>
where
    C: CompletionModel + Send + Sync + 'static,
    R: SessionRepository + 'static,
{
    fn get_event_controls(&self) -> Vec<(Event, String)> {
        let mut event_controls = vec![
            (
                Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)),
                String::from("Move Between Input Prompt Field and the Conversation Area"),
            ),
            (
                Event::Key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)),
                String::from("Scroll Up in the Conversation Area"),
            ),
            (
                Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
                String::from("Scroll Down in the Conversation Area"),
            ),
        ];
        include_delegated_event_controls(&mut event_controls, self.text_input.get_event_controls());
        event_controls
    }
    fn handle_event(&mut self, event: Event) -> anyhow::Result<ControlFlow<(), ()>> {
        if let Event::Key(key_event) = event {
            match &self.current_page_section {
                ChatPageSection::Panel => match (key_event.code, key_event.modifiers) {
                    (KeyCode::Tab, KeyModifiers::NONE) => {
                        self.chat_panel_state.lock().unwrap().set_focused(false);
                        self.current_page_section = ChatPageSection::Input;
                        self.text_input.focused(true);
                    }
                    (KeyCode::Up, KeyModifiers::NONE) => {
                        self.chat_panel_state.lock().unwrap().scroll_up();
                    }
                    (KeyCode::Down, KeyModifiers::NONE) => {
                        self.chat_panel_state.lock().unwrap().scroll_down();
                    }
                    _ => {}
                },
                ChatPageSection::Input => match (key_event.code, key_event.modifiers) {
                    (KeyCode::Tab, KeyModifiers::NONE) => {
                        self.text_input.focused(false);
                        self.current_page_section = ChatPageSection::Panel;
                        self.chat_panel_state.lock().unwrap().set_focused(true);
                    }
                    _ => {
                        // delegate all the other key events to the text input widget
                        // let result = self.text_input.handle_event(event)?;
                        if let ControlFlow::Break(Some(user_input)) =
                            self.text_input.handle_event(event)?
                        {
                            // TODO: is this the right place to store the user's message
                            self.chat_panel_state
                                .lock()
                                .unwrap()
                                .add_chat_message(ChatMessage::new(Role::User, user_input.clone()));
                            // at this point we have confirmed input from the user and can trigger the AI Service
                            // TODO: implement the async trigger for AI Service
                            // fire and forget
                            let _join_handle =
                                self.ai_service.send_message(&String::from("7"), user_input);
                            self.spinner_state.lock().unwrap().set_loading(true);
                        }
                    }
                },
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

impl<C, R> StatefulWidget for Chat<C, R>
where
    C: CompletionModel + Send + Sync + 'static,
    R: SessionRepository + 'static,
{
    type State = ChatState<C, R>;

    fn render(
        self,
        area: ratatui::prelude::Rect,
        buf: &mut ratatui::prelude::Buffer,
        state: &mut Self::State,
    ) {
        let (title_area, chat_panel_area, spinner_area, input_text_area) = {
            let loading = { state.spinner_state.lock().unwrap().get_loading() };
            if loading {
                // for now make the Chat page simple, just a title and the chat panel underneath it with a input text widget
                let horizontal_layout = Layout::vertical([
                    Constraint::Length(2),
                    Constraint::Fill(1),
                    Constraint::Length(1),
                    Constraint::Max(5),
                ]);
                let [title_area, chat_panel_area, spinner_area, input_text_area] =
                    area.layout(&horizontal_layout);
                (
                    title_area,
                    chat_panel_area,
                    Some(spinner_area),
                    input_text_area,
                )
            } else {
                let horizontal_layout = Layout::vertical([
                    Constraint::Length(2),
                    Constraint::Fill(1),
                    Constraint::Max(5),
                ]);
                let [title_area, chat_panel_area, input_text_area] =
                    area.layout(&horizontal_layout);
                (title_area, chat_panel_area, None, input_text_area)
            }
        };

        // render the title for this chat
        let title_paragraph = Paragraph::new(state.title.clone());
        Widget::render(
            title_paragraph,
            Center::builder(title_area)
                .horizontally(false)
                .vertically(false)
                .build()
                .center(),
            buf,
        );

        // render the chat panel for this chat
        let chat_panel = ChatPanel::new();
        let chat_panel_state = &mut state.chat_panel_state.lock().unwrap();
        StatefulWidget::render(chat_panel, chat_panel_area, buf, chat_panel_state);

        // render the dynamic spinner
        if let Some(spinner_area) = spinner_area {
            let spinner = Spinner::new();
            let spinner_state = &mut state.spinner_state.lock().unwrap();
            StatefulWidget::render(spinner, spinner_area, buf, spinner_state);
        }

        // render the input text widget
        Widget::render(&state.text_input, input_text_area, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ai::in_memory_session_repo::InMemorySessionRepository;
    use crate::model::ai::session_manager::SessionManager;
    use crate::service::ai_service::AgentService;
    use crate::test_helpers::buffer::{assert_rendered_output, buffer_to_string};
    use crate::tui::components::chat_panel::ChatPanelState;
    use crate::tui::components::spinner::SpinnerState;
    use crate::tui::components::text_input::TextInput;
    use crate::tui::event::events::AppEvent;
    use crate::tui::service::ai_service::AiService;
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    use futures::future::pending;
    use ratatui::{buffer::Buffer, layout::Rect, widgets::StatefulWidget};
    use rig_core::completion::CompletionModel;
    use rig_core::completion::request::{CompletionError, CompletionRequest, CompletionResponse};
    use rig_core::streaming::StreamingCompletionResponse;
    use std::sync::{Arc, Mutex};
    use tokio::sync::mpsc;

    #[derive(Clone, Debug)]
    struct DummyAgent;

    impl CompletionModel for DummyAgent {
        type Response = ();
        type StreamingResponse = ();
        type Client = ();

        fn make(_client: &Self::Client, _model: impl Into<String>) -> Self {
            DummyAgent
        }

        fn completion(
            &self,
            _request: CompletionRequest,
        ) -> impl std::future::Future<
            Output = Result<CompletionResponse<Self::Response>, CompletionError>,
        > + Send {
            async { pending::<Result<CompletionResponse<Self::Response>, CompletionError>>().await }
        }

        fn stream(
            &self,
            _request: CompletionRequest,
        ) -> impl std::future::Future<
            Output = Result<StreamingCompletionResponse<Self::StreamingResponse>, CompletionError>,
        > + Send {
            async {
                pending::<
                    Result<StreamingCompletionResponse<Self::StreamingResponse>, CompletionError>,
                >()
                .await
            }
        }
    }

    fn make_chat_state() -> ChatState<DummyAgent, InMemorySessionRepository> {
        let chat_panel_state = Arc::new(Mutex::new(ChatPanelState::new()));
        let spinner_state = Arc::new(Mutex::new(SpinnerState::new()));
        let text_input = TextInput::new(String::new());

        let in_memory_repo = Arc::new(InMemorySessionRepository::default());
        let session_manager = Arc::new(SessionManager::new(in_memory_repo));
        let agent_service = Arc::new(AgentService::new(DummyAgent, session_manager));
        let (sender, _receiver) = mpsc::channel::<AppEvent>(1);
        let ai_service = Arc::new(AiService::new(agent_service, sender));

        ChatState {
            ai_service,
            title: String::from(""),
            chat_panel_state,
            spinner_state,
            text_input,
            current_page_section: ChatPageSection::Input,
        }
    }

    #[test]
    fn test_clear_resets_title_chat_panel_and_input() {
        let mut state = make_chat_state();
        state.title = "Test title".to_string();
        state
            .chat_panel_state
            .lock()
            .unwrap()
            .add_chat_message(ChatMessage::new(Role::User, "hello".to_string()));
        state.text_input = TextInput::new("draft".to_string());

        state.clear();

        assert!(state.title.is_empty());
        assert!(
            state
                .chat_panel_state
                .lock()
                .unwrap()
                .chat_messages
                .is_empty()
        );
        assert_eq!(state.text_input.buffer(), "");
        assert!(state.text_input.is_focused());
    }

    #[test]
    fn test_preset_with_chat_data_updates_title_and_panel() {
        let mut state = make_chat_state();
        let new_panel_state = Arc::new(Mutex::new(ChatPanelState::new()));
        new_panel_state
            .lock()
            .unwrap()
            .add_chat_message(ChatMessage::new(Role::Assistant, "reply".to_string()));

        state.preset_with_chat_data("New chat".to_string(), Arc::clone(&new_panel_state));

        assert_eq!(state.title, "New chat");
        assert_eq!(
            state.chat_panel_state.lock().unwrap().chat_messages.len(),
            1
        );
        assert_eq!(
            state.chat_panel_state.lock().unwrap().chat_messages[0].content,
            "reply"
        );
    }

    #[test]
    fn test_handle_event_tab_switches_focus_between_panel_and_input() {
        let mut state = make_chat_state();
        assert!(matches!(state.current_page_section, ChatPageSection::Input));

        let _ = state.handle_event(Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));

        assert!(matches!(state.current_page_section, ChatPageSection::Panel));
        assert!(state.chat_panel_state.lock().unwrap().is_focused());
        assert!(!state.text_input.is_focused());

        let _ = state.handle_event(Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));

        assert!(matches!(state.current_page_section, ChatPageSection::Input));
        assert!(!state.chat_panel_state.lock().unwrap().is_focused());
        assert!(state.text_input.is_focused());
    }

    #[test]
    fn test_handle_event_panel_up_and_down_scrolls_chat_panel() {
        let mut state = make_chat_state();
        state.current_page_section = ChatPageSection::Panel;
        state.chat_panel_state.lock().unwrap().scroll_offset = 1;

        let _ = state.handle_event(Event::Key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)));
        assert_eq!(state.chat_panel_state.lock().unwrap().scroll_offset, 0);
        assert!(!state.chat_panel_state.lock().unwrap().auto_scroll);

        let _ = state.handle_event(Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)));
        assert_eq!(state.chat_panel_state.lock().unwrap().scroll_offset, 1);
        assert!(!state.chat_panel_state.lock().unwrap().auto_scroll);
    }

    #[test]
    fn test_chat_render_displays_title_chat_panel_and_input() {
        let mut state = make_chat_state();
        state.title = "Chat".to_string();

        let area = Rect::new(0, 0, 20, 10);
        let mut buf = Buffer::empty(area);
        let widget = Chat::new();

        StatefulWidget::render(widget, area, &mut buf, &mut state);

        let rendered = buffer_to_string(&buf);
        let expected_output = "
Chat                
                    
┌ Conversation ────▲
│                  █
└──────────────────▼
┌──────────────────┐
│|                 │
│                  │
│                  │
└──────────────────┘";

        assert_rendered_output(&rendered, expected_output);
    }
}
