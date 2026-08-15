use ratatui::style::{Color, Style};
use ratatui::widgets::{Paragraph, StatefulWidget, Widget};

#[derive(Debug)]
pub struct SpinnerState {
    pub loading: bool,
    frame: usize,
}

impl Default for SpinnerState {
    fn default() -> Self {
        Self::new()
    }
}

impl SpinnerState {
    pub fn new() -> Self {
        Self {
            loading: false,
            frame: 0,
        }
    }

    pub fn set_loading(&mut self, loading: bool) {
        self.loading = loading;
        if loading {
            self.frame = 0;
        }
    }

    pub fn get_loading(&self) -> bool {
        self.loading
    }

    pub fn advance(&mut self) {
        if self.loading {
            self.frame = self.frame.wrapping_add(1);
        }
    }
}

#[derive(Debug)]
pub struct Spinner {}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl Spinner {
    pub fn new() -> Self {
        Self {}
    }
}

impl StatefulWidget for Spinner {
    type State = SpinnerState;

    fn render(
        self,
        area: ratatui::prelude::Rect,
        buf: &mut ratatui::prelude::Buffer,
        state: &mut Self::State,
    ) {
        let label = "Loading ";
        let content = if area.width <= label.len() as u16 + 2 {
            let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];
            let frame = frames[state.frame % frames.len()];
            frame.to_string()
        } else {
            let track_width = area
                .width
                .saturating_sub(label.len() as u16)
                .saturating_sub(2)
                .max(3) as usize;
            let cycle = track_width.saturating_mul(2).saturating_sub(2);
            let position = if cycle > 0 {
                let offset = state.frame % cycle;
                if offset < track_width {
                    offset
                } else {
                    cycle - offset
                }
            } else {
                0
            };

            let mut track = String::with_capacity(track_width);
            for idx in 0..track_width {
                if idx == position {
                    track.push('●');
                } else {
                    track.push('─');
                }
            }
            format!("{label}{track}")
        };

        let loading_indicator =
            Paragraph::new(content).style(Style::default().fg(Color::LightBlue));
        Widget::render(loading_indicator, area, buf);
        state.advance();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::buffer::{assert_rendered_output, buffer_to_string};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    #[test]
    fn test_spinner_state_initially_not_loading() {
        let state = SpinnerState::new();
        assert!(!state.get_loading());
        assert_eq!(state.frame, 0);
    }

    #[test]
    fn test_spinner_state_set_loading_resets_frame() {
        let mut state = SpinnerState::new();
        state.frame = 5;
        state.set_loading(true);
        assert!(state.get_loading());
        assert_eq!(state.frame, 0);
    }

    #[test]
    fn test_spinner_state_advance_only_when_loading() {
        let mut state = SpinnerState::new();
        state.advance();
        assert_eq!(state.frame, 0);

        state.set_loading(true);
        state.advance();
        assert_eq!(state.frame, 1);
    }

    #[test]
    fn test_spinner_render_narrow_area_renders_glyph_and_advances_frame() {
        let spinner = Spinner::new();
        let mut state = SpinnerState::new();
        state.set_loading(true);
        let area = Rect::new(0, 0, 5, 1);
        let mut buf = Buffer::empty(area);

        StatefulWidget::render(spinner, area, &mut buf, &mut state);
        let rendered_output = buffer_to_string(&buf);

        assert_rendered_output(&rendered_output, "\n⠋    ");
        assert_eq!(state.frame, 1);
    }

    #[test]
    fn test_spinner_render_track_width_three_at_frame_zero() {
        let spinner = Spinner::new();
        let mut state = SpinnerState::new();
        state.set_loading(true);
        let area = Rect::new(0, 0, 12, 1);
        let mut buf = Buffer::empty(area);

        StatefulWidget::render(spinner, area, &mut buf, &mut state);
        let rendered_output = buffer_to_string(&buf);

        let expected_output = "\nLoading ●── ";
        assert_rendered_output(&rendered_output, expected_output);
        assert_eq!(state.frame, 1);
    }

    #[test]
    fn test_spinner_render_track_bounces_back_and_forth() {
        let spinner = Spinner::new();
        let mut state = SpinnerState::new();
        state.set_loading(true);
        state.frame = 4;
        let area = Rect::new(0, 0, 12, 1);
        let mut buf = Buffer::empty(area);

        StatefulWidget::render(spinner, area, &mut buf, &mut state);
        let rendered_output = buffer_to_string(&buf);

        let expected_output = "\nLoading ●── ";
        assert_rendered_output(&rendered_output, expected_output);
        assert_eq!(state.frame, 5);
    }

    #[test]
    fn test_spinner_render_no_loading_does_not_advance_frame() {
        let spinner = Spinner::new();
        let mut state = SpinnerState::new();
        let area = Rect::new(0, 0, 5, 1);
        let mut buf = Buffer::empty(area);

        StatefulWidget::render(spinner, area, &mut buf, &mut state);
        let rendered_output = buffer_to_string(&buf);

        assert_rendered_output(&rendered_output, "\n⠋    ");
        assert_eq!(state.frame, 0);
    }

    #[test]
    fn test_spinner_render_track_position_at_frame_one() {
        let spinner = Spinner::new();
        let mut state = SpinnerState::new();
        state.set_loading(true);
        state.frame = 1;
        let area = Rect::new(0, 0, 12, 1);
        let mut buf = Buffer::empty(area);

        StatefulWidget::render(spinner, area, &mut buf, &mut state);
        let rendered_output = buffer_to_string(&buf);

        let expected_output = "\nLoading ─●─ ";
        assert_rendered_output(&rendered_output, expected_output);
        assert_eq!(state.frame, 2);
    }
}
