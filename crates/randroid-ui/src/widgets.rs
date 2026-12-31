use crate::ui::{Gesture, Rect, GAP};
use crate::{Color, Draw, Ui};
use std::ops::RangeInclusive;

const PAD: f32 = 18.0;
const CONTROL: f32 = 48.0; // Android's minimum touch target

impl Ui<'_> {
    fn text_at(&mut self, x: f32, y: f32, size: f32, color: Color, text: &str) {
        self.draws.push(Draw::Text { x, y, size, color, text: text.to_owned() });
    }

    fn paragraph(&mut self, text: &str, size: f32, color: Color) {
        let lines = wrap(text, self.width, |s| self.font.width(s, size));
        let line = size * 1.35;
        let r = self.place(line * lines.len() as f32);
        for (i, s) in lines.iter().enumerate() {
            self.text_at(r.x, r.y + i as f32 * line, size, color, s);
        }
    }

    pub fn title(&mut self, text: &str) {
        self.paragraph(text, 30.0, self.theme.text);
    }

    pub fn heading(&mut self, text: &str) {
        self.paragraph(text, 19.0, self.theme.text);
    }

    pub fn label(&mut self, text: &str) {
        self.paragraph(text, 15.0, self.theme.muted);
    }

    /// A rounded panel around whatever `content` adds.
    pub fn card(&mut self, content: impl FnOnce(&mut Ui)) {
        let (x, y, width) = (self.x, self.y, self.width);
        let at = self.draws.len();
        self.x += PAD;
        self.y += PAD;
        self.width = (width - 2.0 * PAD).max(0.0);
        content(self);
        let h = self.y - y - GAP + PAD;
        // Backgrounds go underneath, now that the height is known.
        let shadow = Draw::Rect { x, y: y + 4.0, w: width, h, radius: 22.0, blur: 14.0, color: self.theme.shadow };
        let border = Draw::Rect { x, y, w: width, h, radius: 20.0, blur: 0.0, color: self.theme.outline };
        let fill = Draw::Rect {
            x: x + 1.0,
            y: y + 1.0,
            w: width - 2.0,
            h: h - 2.0,
            radius: 19.0,
            blur: 0.0,
            color: self.theme.surface,
        };
        self.draws.splice(at..at, [shadow, border, fill]);
        self.x = x;
        self.width = width;
        self.y = y + h + GAP;
    }

    fn button_with(&mut self, text: &str, fill: Color, ink: Color) -> bool {
        let r = self.place(CONTROL);
        let pressed = self.pressing(r);
        self.rect(r, CONTROL / 2.0, fill);
        if pressed {
            self.rect(r, CONTROL / 2.0, ink.alpha(0.18));
        }
        let size = 16.0;
        let width = self.font.width(text, size);
        self.text_at(r.x + (r.w - width) / 2.0, r.y + (r.h - size * 1.35) / 2.0, size, ink, text);
        self.tapped(r)
    }

    /// The main action. Returns true on the frame it is tapped.
    pub fn button(&mut self, text: &str) -> bool {
        self.button_with(text, self.theme.accent, self.theme.on_accent)
    }

    /// A quieter, secondary action.
    pub fn button_secondary(&mut self, text: &str) -> bool {
        self.button_with(text, self.theme.track, self.theme.text)
    }

    /// Returns true when the value changes.
    pub fn toggle(&mut self, text: &str, on: &mut bool) -> bool {
        let r = self.place(CONTROL);
        let changed = self.tapped(r);
        if changed {
            *on = !*on;
        }
        self.text_at(r.x, r.y + (r.h - 16.0 * 1.35) / 2.0, 16.0, self.theme.text, text);
        let track = Rect { x: r.x + r.w - 52.0, y: r.y + 9.0, w: 52.0, h: 30.0 };
        let (fill, knob) = if *on {
            (self.theme.accent, self.theme.on_accent)
        } else {
            (self.theme.track, self.theme.muted)
        };
        self.rect(track, 15.0, fill);
        let x = track.x + if *on { 25.0 } else { 3.0 };
        self.rect(Rect { x, y: track.y + 3.0, w: 24.0, h: 24.0 }, 12.0, knob);
        changed
    }

    /// Drag sideways, or tap. Returns true when the value changes.
    pub fn slider(&mut self, value: &mut f32, range: RangeInclusive<f32>) -> bool {
        let r = self.place(CONTROL);
        let (lo, hi) = (*range.start(), *range.end());
        let dragging = self.state.gesture == Gesture::Sliding && r.contains(self.state.start);
        let before = *value;
        let travel = (r.w - 26.0).max(1.0);
        if dragging || self.tapped(r) {
            let t = ((self.state.position.0 - r.x - 13.0) / travel).clamp(0.0, 1.0);
            *value = lo + t * (hi - lo);
        }
        let t = if hi > lo { ((*value - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
        let middle = r.y + r.h / 2.0;
        self.rect(Rect { x: r.x, y: middle - 3.0, w: r.w, h: 6.0 }, 3.0, self.theme.track);
        self.rect(Rect { x: r.x, y: middle - 3.0, w: 13.0 + t * travel, h: 6.0 }, 3.0, self.theme.accent);
        self.rect(Rect { x: r.x + t * travel, y: middle - 13.0, w: 26.0, h: 26.0 }, 13.0, self.theme.accent);
        *value != before
    }

    /// A bar filled to `fraction` (0..=1).
    pub fn progress(&mut self, fraction: f32) {
        let r = self.place(8.0);
        self.rect(r, 4.0, self.theme.track);
        let w = r.w * fraction.clamp(0.0, 1.0);
        if w > 0.0 {
            self.rect(Rect { w, ..r }, 4.0, self.theme.accent);
        }
    }
}

/// Greedy word wrap. A word wider than the column gets a line to itself.
fn wrap(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if line.is_empty() || measure(&candidate) <= width {
                line = candidate;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Input, TextMeasure, UiState};
    use randroid::{Event, Insets, Touch};

    struct Mono;
    impl TextMeasure for Mono {
        fn width(&self, text: &str, size: f32) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    fn input(width: f32) -> Input {
        Input { width, height: 800.0, density: 1.0, insets: Insets::default() }
    }

    fn touch(kind: Touch, x: f32, y: f32) -> Event {
        Event::Touch { kind, id: 0, x, y }
    }

    /// Runs one frame with a single button at the top; true if it was clicked.
    fn button_frame(state: &mut UiState, events: &[Event]) -> bool {
        let mut ui = Ui::new(state, &Mono, input(400.0), false, events);
        let clicked = ui.button("ok");
        ui.finish();
        clicked
    }

    #[test]
    fn wraps_at_word_boundaries() {
        let lines = wrap("aaa bbb ccc", 7.0, |s| s.len() as f32);
        assert_eq!(lines, ["aaa bbb", "ccc"]);
    }

    #[test]
    fn grid_adds_columns_on_wide_screens() {
        for (screen, expected) in [(400.0, 1), (900.0, 3)] {
            let mut state = UiState::default();
            let mut ui = Ui::new(&mut state, &Mono, input(screen), false, &[]);
            let mut lefts = Vec::new();
            ui.grid(240.0, 3, |ui, _| {
                lefts.push(ui.x as i32);
                ui.progress(1.0);
            });
            lefts.sort();
            lefts.dedup();
            assert_eq!(lefts.len(), expected, "screen {screen}");
        }
    }

    #[test]
    fn a_tap_clicks_even_within_one_frame() {
        let mut state = UiState::default();
        let tap = [touch(Touch::Down, 50.0, 40.0), touch(Touch::Up, 50.0, 40.0)];
        assert!(button_frame(&mut state, &tap));
        assert!(!button_frame(&mut state, &[]), "a tap clicks once");
    }

    #[test]
    fn drags_and_cancels_do_not_click() {
        let down = touch(Touch::Down, 50.0, 40.0);
        let mut state = UiState::default();
        let drag = [down, touch(Touch::Move, 50.0, 90.0), touch(Touch::Up, 50.0, 40.0)];
        assert!(!button_frame(&mut state, &drag));

        let mut state = UiState::default();
        assert!(!button_frame(&mut state, &[down, touch(Touch::Cancel, 50.0, 40.0)]));
    }

    #[test]
    fn slider_follows_a_sideways_drag() {
        let mut state = UiState::default();
        let events = [touch(Touch::Down, 30.0, 40.0), touch(Touch::Move, 500.0, 42.0)];
        let mut ui = Ui::new(&mut state, &Mono, input(400.0), false, &events);
        let mut value = 0.0;
        assert!(ui.slider(&mut value, 0.0..=10.0));
        assert_eq!(value, 10.0);
    }
}
