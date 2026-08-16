use ratatui::{
    style::{Color, Style},
    text::{Line, Span, Text},
    widgets::{
        Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, StatefulWidget,
        Widget, Wrap,
    },
};
use tracing::debug;
use unicode_width::UnicodeWidthStr;

fn wrapped_line_count(line: &str, width: usize) -> u16 {
    if width == 0 {
        return 1;
    }

    let line_width = line.width();
    let count = line_width.div_ceil(width);
    count.max(1).try_into().unwrap_or(u16::MAX)
}

fn header_for_message(role: &Role) -> &'static str {
    match role {
        Role::User => "\n👤 You:",
        Role::Assistant => "\n🤖 Agent:",
        Role::System => "\n⚙️ System:",
        Role::Tool => "\n🛠️ Tool Output:",
    }
}

use crate::model::ai::context::{ChatMessage, Role};

/// `ChatPanelState` represents the state of stateful widget for maintaining the chat/conversation with the AI agent
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[derive(Default)]
pub enum ScrollStrategy {
    /// Always align the visible window to the bottom of the full text.
    Bottom,
    /// Always scroll to the start line of the last message.
    LastMessageStart,
    /// Scroll to the last message's start unless the message is shorter than
    /// the visible window, in which case fall back to the bottom.
    #[default]
    LastMessageStartWithBottomFallback,
    /// Do not change the scroll offset automatically.
    Disabled,
}


pub struct ChatPanelState {
    pub chat_messages: Vec<ChatMessage>,
    pub scroll_offset: u16,
    pub auto_scroll: bool,
    pub scroll_strategy: ScrollStrategy,
    pub focused: bool,
}

impl Default for ChatPanelState {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatPanelState {
    pub fn new() -> Self {
        Self::with_scroll_strategy(ScrollStrategy::default())
    }

    pub fn with_scroll_strategy(scroll_strategy: ScrollStrategy) -> Self {
        Self {
            chat_messages: vec![],
            scroll_offset: 0,
            auto_scroll: true,
            scroll_strategy,
            focused: false,
        }
    }

    pub fn add_chat_message(&mut self, chat_message: ChatMessage) {
        self.chat_messages.push(chat_message);
    }

    pub fn add_chat_messages(&mut self, chat_messages: &mut Vec<ChatMessage>) {
        self.chat_messages.append(chat_messages);
    }

    pub fn set_auto_scroll(&mut self, auto_scroll: bool) {
        self.auto_scroll = auto_scroll;
    }

    pub fn set_scroll_strategy(&mut self, scroll_strategy: ScrollStrategy) {
        self.scroll_strategy = scroll_strategy;
    }

    pub fn scroll_up(&mut self) {
        debug!("Scrolling Up");
        self.set_auto_scroll(false);
        self.scroll_offset = self.scroll_offset.saturating_sub(1);
    }

    pub fn scroll_down(&mut self) {
        debug!("Scrolling Down");
        self.set_auto_scroll(false);
        self.scroll_offset = self.scroll_offset.saturating_add(1);
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }
}

pub struct ChatPanel {}

impl Default for ChatPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatPanel {
    pub fn new() -> Self {
        Self {}
    }
}

impl StatefulWidget for ChatPanel {
    type State = ChatPanelState;
    fn render(
        self,
        area: ratatui::prelude::Rect,
        buf: &mut ratatui::prelude::Buffer,
        state: &mut Self::State,
    ) {
        // let's build the formatted text from the chat's history
        let mut formatted_text = Text::default();
        let mut visual_lines = Vec::new();

        for message in &state.chat_messages {
            let (header, color) = match message.role {
                Role::User => ("\n👤 You:", Color::Cyan),
                Role::Assistant => ("\n🤖 Agent:", Color::Green),
                Role::System => ("\n⚙️ System:", Color::DarkGray),
                Role::Tool => ("\n🛠️ Tool Output:", Color::Yellow),
            };

            formatted_text.push_line(Line::from(Span::styled(
                header,
                Style::default().fg(color).bold(),
            )));
            visual_lines.push(header.to_string());

            for line in message.content.lines() {
                let rendered_line = format!(" {line}");
                formatted_text.push_line(Line::from(rendered_line.clone()));
                visual_lines.push(rendered_line);
            }
        }

        let inner_width = area.width.saturating_sub(2) as usize;
        let total_lines: u16 = visual_lines
            .iter()
            .map(|line| wrapped_line_count(line, inner_width))
            .sum();

        let content_height = area.height.saturating_sub(2);
        let max_scroll_offset = total_lines.saturating_sub(content_height);

        if state.auto_scroll {
            state.scroll_offset = match state.scroll_strategy {
                ScrollStrategy::Disabled => state.scroll_offset,
                ScrollStrategy::Bottom => max_scroll_offset,
                ScrollStrategy::LastMessageStart => {
                    let mut line_index = 0;
                    let mut last_message_start = 0;
                    for message in &state.chat_messages {
                        last_message_start = line_index;
                        line_index +=
                            wrapped_line_count(header_for_message(&message.role), inner_width);
                        for line in message.content.lines() {
                            line_index += wrapped_line_count(&format!(" {line}"), inner_width);
                        }
                    }
                    last_message_start.min(max_scroll_offset)
                }
                ScrollStrategy::LastMessageStartWithBottomFallback => {
                    let mut line_index = 0;
                    let mut last_message_start = 0;
                    let mut last_message_lines = 0;
                    for message in &state.chat_messages {
                        last_message_start = line_index;
                        let message_lines =
                            wrapped_line_count(header_for_message(&message.role), inner_width)
                                + message
                                    .content
                                    .lines()
                                    .map(|line| {
                                        wrapped_line_count(&format!(" {line}"), inner_width)
                                    })
                                    .sum::<u16>();
                        line_index += message_lines;
                        last_message_lines = message_lines;
                    }
                    let start_offset = last_message_start.min(max_scroll_offset);
                    let bottom_offset = max_scroll_offset;
                    if last_message_lines >= content_height {
                        start_offset
                    } else {
                        bottom_offset
                    }
                }
            };
        }

        if state.scroll_strategy != ScrollStrategy::Disabled {
            state.scroll_offset = state.scroll_offset.min(max_scroll_offset);
        }

        let border_style = if state.focused {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default()
        };

        let paragraph = Paragraph::new(formatted_text)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(border_style)
                    .title(" Conversation "),
            )
            .wrap(Wrap { trim: false })
            .scroll((state.scroll_offset, 0));
        paragraph.render(area, buf);

        let scrollbar_content_length = (max_scroll_offset + 1).max(1) as usize;
        let scrollbar_position = state.scroll_offset.min(max_scroll_offset) as usize;
        let mut scrollbar_state = ScrollbarState::new(scrollbar_content_length)
            .position(scrollbar_position)
            .viewport_content_length(content_height as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("▲"))
            .end_symbol(Some("▼"));
        StatefulWidget::render(scrollbar, area, buf, &mut scrollbar_state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::buffer::{assert_rendered_output, buffer_to_string};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::widgets::StatefulWidget;

    fn make_message(role: Role, content: &str) -> ChatMessage {
        ChatMessage::new(role, content.to_string())
    }

    #[test]
    fn test_render_renders_empty_chat_panel() {
        let mut state = ChatPanelState::new();
        let area = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(area);

        let panel = ChatPanel::new();
        StatefulWidget::render(panel, area, &mut buf, &mut state);

        let rendered = buffer_to_string(&buf);
        let expected_output = "
┌ Conversation ────▲
│                  █
│                  █
│                  █
└──────────────────▼";

        assert_rendered_output(&rendered, expected_output);
        assert_eq!(state.scroll_offset, 0);
    }

    #[test]
    fn test_scroll_up_and_down_disable_auto_scroll_and_clamp() {
        let mut state = ChatPanelState::new();
        state.scroll_offset = 2;

        state.scroll_up();
        assert_eq!(state.scroll_offset, 1);
        assert!(!state.auto_scroll);

        state.scroll_up();
        state.scroll_up();
        assert_eq!(state.scroll_offset, 0);

        state.scroll_down();
        assert_eq!(state.scroll_offset, 1);
        assert!(!state.auto_scroll);
    }

    #[test]
    fn test_auto_scroll_bottom_strategy_moves_to_bottom() {
        let mut state = ChatPanelState::with_scroll_strategy(ScrollStrategy::Bottom);
        state.add_chat_message(make_message(
            Role::User,
            "line1\nline2\nline3\nline4\nline5",
        ));
        state.add_chat_message(make_message(Role::Assistant, "line6\nline7\nline8\nline9"));

        let area = Rect::new(0, 0, 20, 8);
        let mut buf = Buffer::empty(area);
        let panel = ChatPanel::new();

        StatefulWidget::render(panel, area, &mut buf, &mut state);

        let expected_max_offset =
            ((1 + 5 + 1 + 4) as u16).saturating_sub(area.height.saturating_sub(2));
        assert_eq!(state.scroll_offset, expected_max_offset);
    }

    #[test]
    fn test_auto_scroll_last_message_start_strategy_sets_start_of_last_message() {
        let mut state = ChatPanelState::with_scroll_strategy(ScrollStrategy::LastMessageStart);
        state.add_chat_message(make_message(Role::User, "first"));
        state.add_chat_message(make_message(Role::Assistant, "line1\nline2\nline3"));

        let area = Rect::new(0, 0, 28, 5);
        let mut buf = Buffer::empty(area);
        let panel = ChatPanel::new();

        StatefulWidget::render(panel, area, &mut buf, &mut state);

        assert_eq!(state.scroll_offset, 2);

        let rendered = buffer_to_string(&buf);
        let expected_output = "
┌ Conversation ────────────▲
│🤖  Agent:                 ║
│ line1                    █
│ line2                    █
└──────────────────────────▼";

        assert_rendered_output(&rendered, expected_output);
    }

    #[test]
    fn test_auto_scroll_last_message_start_with_bottom_fallback_prefers_bottom_for_short_last_message()
     {
        let mut state = ChatPanelState::with_scroll_strategy(
            ScrollStrategy::LastMessageStartWithBottomFallback,
        );
        state.add_chat_message(make_message(Role::User, "first"));
        state.add_chat_message(make_message(Role::Assistant, "short"));

        let area = Rect::new(0, 0, 28, 8);
        let mut buf = Buffer::empty(area);
        let panel = ChatPanel::new();

        StatefulWidget::render(panel, area, &mut buf, &mut state);

        assert_eq!(state.scroll_offset, 0);

        let rendered = buffer_to_string(&buf);
        assert!(
            !rendered.contains('║'),
            "Short content should render a full-height scrollbar thumb instead of a partial track"
        );

        let expected_output = "
┌ Conversation ────────────▲
│👤  You:                   █
│ first                    █
│🤖  Agent:                 █
│ short                    █
│                          █
│                          █
└──────────────────────────▼";

        assert_rendered_output(&rendered, expected_output);
    }

    #[test]
    fn test_auto_scroll_last_message_start_with_bottom_fallback_prefer_last_message_start_for_long_last_message()
     {
        let mut state = ChatPanelState::with_scroll_strategy(
            ScrollStrategy::LastMessageStartWithBottomFallback,
        );
        state.add_chat_message(make_message(Role::User, "first"));
        state.add_chat_message(make_message(Role::Assistant, "line1\nline2"));

        let area = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(area);
        let panel = ChatPanel::new();

        StatefulWidget::render(panel, area, &mut buf, &mut state);

        assert_eq!(state.scroll_offset, 2);

        let rendered = buffer_to_string(&buf);
        let expected_output = "
┌ Conversation ────▲
│🤖  Agent:         ║
│ line1            █
│ line2            █
└──────────────────▼";

        assert_rendered_output(&rendered, expected_output);
    }

    #[test]
    fn test_auto_scroll_disabled_preserves_existing_scroll_offset() {
        let mut state = ChatPanelState::with_scroll_strategy(ScrollStrategy::Disabled);
        state.auto_scroll = false;
        state.scroll_offset = 1;
        state.add_chat_message(make_message(Role::User, "first"));

        let area = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(area);
        let panel = ChatPanel::new();

        StatefulWidget::render(panel, area, &mut buf, &mut state);

        assert_eq!(state.scroll_offset, 1);
    }

    #[test]
    fn test_wrapped_long_message_counts_visual_lines_for_scrolling() {
        let mut state = ChatPanelState::new();
        state.add_chat_message(make_message(Role::User, "first"));
        let long_line = "This line is definitely longer than the panel width and should wrap.";
        state.add_chat_message(make_message(Role::Assistant, long_line));

        let area = Rect::new(0, 0, 20, 6);
        let mut buf = Buffer::empty(area);
        let panel = ChatPanel::new();

        StatefulWidget::render(panel, area, &mut buf, &mut state);

        // Because the last message wraps to multiple visual lines and the first message is above it,
        // the default bottom-fallback strategy should not leave the scroll offset at zero.
        assert!(state.scroll_offset > 0);
        assert!(state.scroll_offset < 10);
    }
}
