use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Constraint, Layout},
    text::{Line, Text},
    widgets::{Block, Borders, Paragraph, StatefulWidget, Widget, Wrap},
};

use crate::tui::pages::common::Center;

#[derive(Debug, Default, Clone)]
pub struct HelpState {
    pub title: String,
    pub message: String,
    pub navigation: Vec<(Event, String)>,
}

impl HelpState {
    pub fn preset_with(
        &mut self,
        title: String,
        message: String,
        navigation: Vec<(Event, String)>,
    ) {
        self.title = title;
        self.message = message;
        self.navigation = navigation;
    }

    pub fn clear(&mut self) {
        self.title = String::from("");
        self.message = String::from("");
        self.navigation = vec![];
    }
}

#[derive(Debug, Default)]
pub struct Help {}

impl Help {}

impl StatefulWidget for Help {
    type State = HelpState;

    fn render(
        self,
        area: ratatui::prelude::Rect,
        buf: &mut ratatui::prelude::Buffer,
        state: &mut Self::State,
    ) {
        let layout = Layout::vertical([
            Constraint::Length(2),
            Constraint::Max(6),
            Constraint::Fill(1),
        ]);
        let [title_area, help_message_area, navigation_instruction_area] = area.layout(&layout);

        // render the title
        let title = Paragraph::new(state.title.clone());
        Widget::render(
            title,
            Center::builder(title_area)
                .horizontally(true)
                .vertically(false)
                .build()
                .center(),
            buf,
        );

        // render the help message
        let mut formatted_help_message = Text::default();
        // push the actual message's content
        for line in state.message.lines() {
            formatted_help_message.push_line(Line::from(format!(" {line}")));
        }
        let help_message_paragraph = Paragraph::new(formatted_help_message)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Help Message "),
            )
            .wrap(Wrap { trim: false });
        Widget::render(help_message_paragraph, help_message_area, buf);

        // render the navigation instruction
        let mut formatted_navigation_message = Text::default();
        // push the actual navigation's content
        for line in create_navigation_message(&state.navigation).split("|") {
            let trimmed_line = line.trim();
            formatted_navigation_message.push_line(Line::from(format!(" {trimmed_line}")));
        }
        let navigation_message_paragraph = Paragraph::new(formatted_navigation_message)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Navigation Helper "),
            )
            .wrap(Wrap { trim: false });
        Widget::render(
            navigation_message_paragraph,
            navigation_instruction_area,
            buf,
        );
    }
}

/// creates a helper navigation message/instruction for the purpose of being displayed
fn create_navigation_message(event_controls: &Vec<(Event, String)>) -> String {
    let mut parts = Vec::new();
    for (event, desc) in event_controls {
        let key_str = match event {
            Event::Key(KeyEvent {
                code, modifiers, ..
            }) => {
                let mut mod_str = String::new();
                if modifiers.contains(KeyModifiers::CONTROL) {
                    mod_str.push_str("Ctrl+");
                }
                if modifiers.contains(KeyModifiers::ALT) {
                    mod_str.push_str("Alt+");
                }
                if modifiers.contains(KeyModifiers::SHIFT) {
                    mod_str.push_str("Shift+");
                }
                let key = match code {
                    KeyCode::Char(c) => format!("'{}'", c),
                    KeyCode::Enter => "Enter".to_string(),
                    KeyCode::Esc => "Esc".to_string(),
                    KeyCode::Tab => "Tab".to_string(),
                    KeyCode::Backspace => "Backspace".to_string(),
                    KeyCode::Left => "←".to_string(),
                    KeyCode::Right => "→".to_string(),
                    KeyCode::Up => "↑".to_string(),
                    KeyCode::Down => "↓".to_string(),
                    other => format!("{:?}", other),
                };
                format!("{}{}", mod_str, key)
            }
            // You can add more event types if needed
            _ => format!("{:?}", event),
        };
        parts.push(format!("{}: {}", key_str, desc));
    }
    parts.join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::buffer::{assert_rendered_output, buffer_to_string};
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::widgets::StatefulWidget;

    #[test]
    fn test_help_state_preset_with_and_clear() {
        let mut state = HelpState::default();

        state.preset_with(
            "Help title".to_string(),
            "line one\nline two".to_string(),
            vec![(
                Event::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE)),
                "Action".to_string(),
            )],
        );

        assert_eq!(state.title, "Help title");
        assert_eq!(state.message, "line one\nline two");
        assert_eq!(state.navigation.len(), 1);

        state.clear();

        assert!(state.title.is_empty());
        assert!(state.message.is_empty());
        assert!(state.navigation.is_empty());
    }

    #[test]
    fn test_create_navigation_message_empty() {
        let navigation: Vec<(Event, String)> = vec![];
        let message = create_navigation_message(&navigation);

        assert!(message.is_empty());
    }

    #[test]
    fn test_create_navigation_message_formats_key_events() {
        let navigation = vec![
            (
                Event::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE)),
                "Action".to_string(),
            ),
            (
                Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL)),
                "Submit".to_string(),
            ),
            (
                Event::Key(KeyEvent::new(
                    KeyCode::Left,
                    KeyModifiers::ALT | KeyModifiers::SHIFT,
                )),
                "Move left".to_string(),
            ),
        ];

        let message = create_navigation_message(&navigation);

        assert_eq!(
            message,
            "'a': Action | Ctrl+Enter: Submit | Alt+Shift+←: Move left"
        );
    }

    #[test]
    fn test_help_render_displays_title_help_message_and_navigation() {
        let mut state = HelpState {
            title: "HELP".to_string(),
            message: "line one\nline two".to_string(),
            navigation: vec![
                (
                    Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL)),
                    "Submit".to_string(),
                ),
                (
                    Event::Key(KeyEvent::new(
                        KeyCode::Left,
                        KeyModifiers::ALT | KeyModifiers::SHIFT,
                    )),
                    "Move left".to_string(),
                ),
            ],
        };

        let area = Rect::new(0, 0, 40, 12);
        let mut buf = Buffer::empty(area);
        let widget = Help::default();
        StatefulWidget::render(widget, area, &mut buf, &mut state);

        let rendered = buffer_to_string(&buf);
        let expected_output = "
HELP                                    
                                        
┌ Help Message ────────────────────────┐
│ line one                             │
│ line two                             │
│                                      │
│                                      │
└──────────────────────────────────────┘
┌ Navigation Helper ───────────────────┐
│ Ctrl+Enter: Submit                   │
│ Alt+Shift+←: Move left               │
└──────────────────────────────────────┘";

        assert_rendered_output(&rendered, expected_output);
    }

    #[test]
    fn test_help_render_with_empty_message_and_navigation() {
        let mut state = HelpState::default();
        state.title = "EMPTY".to_string();

        let area = Rect::new(0, 0, 36, 10);
        let mut buf = Buffer::empty(area);
        let widget = Help::default();
        StatefulWidget::render(widget, area, &mut buf, &mut state);

        let rendered = buffer_to_string(&buf);
        let expected_output = "
EMPTY                               
                                    
┌ Help Message ────────────────────┐
│                                  │
│                                  │
│                                  │
│                                  │
└──────────────────────────────────┘
┌ Navigation Helper ───────────────┐
└──────────────────────────────────┘";

        assert_rendered_output(&rendered, expected_output);
    }
}
