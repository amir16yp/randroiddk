//! Sidebars, top bars and bottom panels.

use crate::ui::{Gesture, Rect, GAP};
use crate::{Draw, Ui};

const PAD: f32 = 10.0;
const BAR: f32 = 56.0;
/// Room the drawer always leaves to tap it shut.
const PEEK: f32 = 56.0;

impl Ui<'_> {
    /// Runs `content` in its own scrolling, clipped region and returns the
    /// height it used.
    fn region(&mut self, id: &str, rect: Rect, interactive: bool, content: impl FnOnce(&mut Ui)) -> f32 {
        let saved = (self.x, self.width, self.y, self.clip, self.interactive, self.in_panel);
        let offset = self.state.scroll(id, rect, interactive && (!self.state.modal || self.in_dialog));
        self.x = rect.x + PAD;
        self.width = (rect.w - 2.0 * PAD).max(0.0);
        self.y = rect.y + PAD - offset;
        self.clip = rect;
        self.interactive = interactive;
        self.in_panel = true;
        self.draws.push(Draw::Clip { x: rect.x, y: rect.y, w: rect.w, h: rect.h });
        content(self);
        self.draws.push(Draw::Unclip);
        let height = (self.y + offset - rect.y - GAP + PAD).max(0.0);
        self.state.scrolls.entry(id.to_owned()).or_default().max = (height - rect.h).max(0.0);
        (self.x, self.width, self.y, self.clip, self.interactive, self.in_panel) = saved;
        height
    }

    /// A column at the leading edge. Several sit side by side. On narrow
    /// screens they become a drawer, opened by [`Ui::top_bar`]'s menu button or
    /// a swipe.
    pub fn sidebar(&mut self, id: &str, width: f32, content: impl FnOnce(&mut Ui)) {
        let first = self.sidebars_width == 0.0;
        self.sidebars_width += width;
        // On the very first frame the total is not known yet.
        self.drawer_mode |= self.state.sidebars_width == 0.0 && self.area.w - width < 360.0;
        let color = if first { self.theme.track } else { self.theme.surface };
        let outer = Rect::new(0.0, 0.0, self.screen.0, self.screen.1);

        if !self.drawer_mode {
            let mut rect = Rect::new(self.area.x, self.area.y, width, self.area.h);
            if self.rtl {
                rect.x = self.area.x + self.area.w - width;
            } else {
                self.area.x += width;
            }
            self.area.w = (self.area.w - width).max(0.0);
            // The background runs under the system bars.
            self.rect(Rect::new(rect.x, 0.0, width, self.screen.1), 0.0, color);
            self.region(id, rect, true, content);
            return;
        }
        let open = self.drawer_was_open;
        let dragging = self.state.gesture == Gesture::Sliding && !self.state.released && !self.state.slider_used;
        if first && dragging && !self.state.modal {
            let sign = if self.rtl { -1.0 } else { 1.0 };
            let travel = (self.state.position.0 - self.state.start.0) * sign;
            let total = self.state.sidebars_width.min(self.screen.0 - PEEK).max(1.0);
            self.hold("drawer", (f32::from(u8::from(open)) + travel / total).clamp(0.0, 1.0));
        }
        let shown = self.spring("drawer", 0.0, if open { 1.0 } else { 0.0 });
        if !open && shown <= 0.001 {
            return;
        }
        std::mem::swap(&mut self.draws, &mut self.overlay);
        if first {
            self.rect(outer, 0.0, crate::Color::rgba(0, 0, 0, 0.5 * shown.clamp(0.0, 1.0)));
        }
        let room = (self.screen.0 - PEEK - self.drawer_width).max(0.0);
        let width = width.min(room);
        let start = if first { 0.0 } else { self.insets.0 };
        let x = self.mirror(outer, start + self.drawer_width, width);
        let at = self.draws.len();
        // Never past its resting place, so no gap opens at the edge.
        let away = (1.0 - shown.min(1.0)) * self.state.sidebars_width.min(self.screen.0 - PEEK);
        let dx = if self.rtl { away } else { -away };
        self.rect(Rect::new(x, 0.0, width, self.screen.1), 0.0, color);
        let rect = Rect::new(x, self.insets.1, width, self.screen.1 - self.insets.1 - self.insets.3);
        self.region(id, rect, open, content);
        crate::motion::transform(&mut self.draws[at..], dx, 0.0, 1.0);
        self.drawer_width += width;
        std::mem::swap(&mut self.draws, &mut self.overlay);
    }

    /// Handles the gestures that open and close the drawer.
    pub(crate) fn finish_drawer(&mut self) {
        self.state.sidebars_width = self.sidebars_width;
        if !self.drawer_mode || !self.state.released || self.sidebars_width == 0.0 {
            return;
        }
        let sign = if self.rtl { -1.0 } else { 1.0 };
        let travel = (self.state.position.0 - self.state.start.0) * sign;
        let sideways = self.state.gesture == Gesture::Sliding && !self.slider_used;
        if !self.drawer_was_open {
            self.state.drawer_open |= sideways && travel > 60.0;
            return;
        }
        let from_edge = if self.rtl { self.screen.0 - self.state.start.0 } else { self.state.start.0 };
        let outside = self.state.gesture == Gesture::Pending && from_edge > self.drawer_width;
        if outside || (sideways && travel < -60.0) {
            self.state.drawer_open = false;
            self.consumed |= outside;
        }
    }

    pub fn open_drawer(&mut self) {
        self.state.drawer_open = self.drawer_mode;
    }

    pub fn close_drawer(&mut self) {
        self.state.drawer_open = false;
    }

    /// A title bar. Shows a menu button when there is a drawer to open.
    pub fn top_bar(&mut self, title: &str) {
        let rect = Rect::new(self.area.x, self.area.y, self.area.w, BAR);
        self.rect(Rect::new(rect.x, 0.0, rect.w, rect.y + BAR), 0.0, self.theme.surface);
        self.rect(Rect::new(rect.x, rect.y + BAR - 1.0, rect.w, 1.0), 0.0, self.theme.outline);
        let mut inset = 18.0;
        if self.drawer_mode && self.sidebars_width > 0.0 {
            let button = Rect::new(self.mirror(rect, rect.x + 4.0, 48.0), rect.y + 4.0, 48.0, 48.0);
            for line in 0..3 {
                let y = button.y + 16.0 + 7.0 * line as f32;
                self.rect(Rect::new(button.x + 14.0, y, 20.0, 2.0), 1.0, self.theme.text);
            }
            let interactive = std::mem::replace(&mut self.interactive, !self.drawer_was_open);
            let clip = std::mem::replace(&mut self.clip, rect);
            if self.tapped(button) {
                self.state.drawer_open = true;
            }
            (self.interactive, self.clip) = (interactive, clip);
            inset = 60.0;
        }
        let size = 19.0;
        let (w, h) = self.platform.text_size(title, size, None);
        let x = self.mirror(rect, rect.x + inset, w);
        self.text(x, rect.y + (BAR - h) / 2.0, size, self.theme.text, title);
        self.area.y += BAR;
        self.area.h = (self.area.h - BAR).max(0.0);
    }

    /// A panel along the bottom, as tall as its content. It rides above the
    /// keyboard.
    pub fn bottom_panel(&mut self, id: &str, content: impl FnOnce(&mut Ui)) {
        let height = self.state.heights.get(id).copied().unwrap_or(BAR + PAD).min(self.area.h);
        let rect = Rect::new(self.area.x, self.area.y + self.area.h - height, self.area.w, height);
        self.rect(Rect::new(rect.x, rect.y, rect.w, self.screen.1 - rect.y), 0.0, self.theme.surface);
        self.rect(Rect::new(rect.x, rect.y, rect.w, 1.0), 0.0, self.theme.outline);
        let interactive = !self.drawer_was_open;
        let used = self.region(id, rect, interactive, content);
        self.state.heights.insert(id.to_owned(), used);
        self.area.h -= height;
    }
}
