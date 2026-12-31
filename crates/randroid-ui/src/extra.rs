//! Choices, indicators, disclosure, dialogs and toasts.

use crate::motion::transform;
use crate::ui::{Rect, GAP, MARGIN};
use crate::{Color, Draw, Ui};
use std::ops::RangeInclusive;

const ROW: f32 = 48.0;
const PAD: f32 = 18.0;
/// Seconds a toast stays up.
const TOAST: f32 = 3.0;

impl Ui<'_> {
    pub fn divider(&mut self) {
        let r = self.place(1.0);
        self.rect(r, 0.0, self.theme.outline);
    }

    /// Extra room, in dp.
    pub fn spacer(&mut self, height: f32) {
        self.place((height - GAP).max(0.0));
    }

    /// Text at the leading side of `r`, `indent` dp in.
    fn leading(&mut self, r: Rect, indent: f32, size: f32, color: Color, text: &str) {
        let (w, h) = self.platform.text_size(text, size, None);
        let x = self.mirror(r, r.x + indent, w);
        self.text(x, r.y + (r.h - h) / 2.0, size, color, text);
    }

    /// Returns true when the value changes.
    pub fn checkbox(&mut self, text: &str, on: &mut bool) -> bool {
        let r = self.place(ROW);
        let changed = self.tapped(r);
        if changed {
            *on = !*on;
        }
        let key = self.key("check", text);
        let t = self.animate(&key, if *on { 1.0 } else { 0.0 }).max(0.0);
        let square = Rect::new(self.mirror(r, r.x, 24.0), r.y + 12.0, 24.0, 24.0);
        self.rect(square, 6.0, self.theme.muted);
        self.rect(Rect::new(square.x + 2.0, square.y + 2.0, 20.0, 20.0), 4.0, self.theme.background);
        if t > 0.01 {
            let side = 24.0 * t;
            let middle = (square.x + 12.0 - side / 2.0, square.y + 12.0 - side / 2.0);
            self.rect(Rect::new(middle.0, middle.1, side, side), 6.0, self.theme.accent);
        }
        if *on {
            self.centered(square, 16.0, self.theme.on_accent, "✓");
        }
        self.leading(r, 36.0, 16.0, self.theme.text, text);
        changed
    }

    /// One of several choices; `selected` holds the chosen `value`. Returns
    /// true when this one is picked.
    pub fn radio(&mut self, text: &str, selected: &mut usize, value: usize) -> bool {
        let r = self.place(ROW);
        let changed = self.tapped(r) && *selected != value;
        if changed {
            *selected = value;
        }
        let on = *selected == value;
        let key = self.key("radio", text);
        let t = self.animate(&key, if on { 1.0 } else { 0.0 }).max(0.0);
        let x = self.mirror(r, r.x, 24.0);
        let ring = if on { self.theme.accent } else { self.theme.muted };
        self.rect(Rect::new(x, r.y + 12.0, 24.0, 24.0), 12.0, ring);
        self.rect(Rect::new(x + 2.0, r.y + 14.0, 20.0, 20.0), 10.0, self.theme.background);
        let d = 12.0 * t;
        if d > 0.1 {
            self.rect(Rect::new(x + 12.0 - d / 2.0, r.y + 24.0 - d / 2.0, d, d), d / 2.0, self.theme.accent);
        }
        self.leading(r, 36.0, 16.0, self.theme.text, text);
        changed
    }

    /// A row of pills to switch filters on and off, wrapping as needed.
    /// Returns true when one changes.
    pub fn chips(&mut self, items: &mut [(&str, bool)]) -> bool {
        self.ensure_content();
        let mut rows = Vec::new();
        let (mut x, mut y) = (0.0, 0.0);
        for (text, _) in items.iter() {
            let w = (self.platform.text_size(text, 14.0, None).0 + 28.0).min(self.width);
            if x > 0.0 && x + w > self.width {
                (x, y) = (0.0, y + 36.0 + 8.0);
            }
            rows.push((x, y, w));
            x += w + 8.0;
        }
        let area = self.place(if items.is_empty() { 0.0 } else { y + 36.0 });
        let mut changed = false;
        for ((text, on), (x, y, w)) in items.iter_mut().zip(rows) {
            let r = Rect::new(self.mirror(area, area.x + x, w), area.y + y, w, 36.0);
            if self.tapped(r) {
                *on = !*on;
                changed = true;
            }
            let (fill, ink) = if *on {
                (self.theme.accent, self.theme.on_accent)
            } else {
                (self.theme.track, self.theme.text)
            };
            self.rect(r, 18.0, fill);
            self.centered(r, 14.0, ink, text);
        }
        changed
    }

    /// A label with a count in a red pill.
    pub fn badge(&mut self, text: &str, count: u32) {
        let r = self.place(32.0);
        self.leading(r, 0.0, 16.0, self.theme.text, text);
        let number = if count > 99 { "99+".to_owned() } else { count.to_string() };
        let w = (self.platform.text_size(&number, 13.0, None).0 + 14.0).max(24.0);
        let pill = Rect::new(self.mirror(r, r.x + r.w - w, w), r.y + 4.0, w, 24.0);
        self.rect(pill, 12.0, Color::hex(0xe5484d));
        self.centered(pill, 13.0, Color::rgb(255, 255, 255), &number);
    }

    /// A number with minus and plus buttons. Returns true when it changes.
    pub fn stepper(&mut self, text: &str, value: &mut i32, range: RangeInclusive<i32>) -> bool {
        let r = self.place(ROW);
        let before = *value;
        self.leading(r, 0.0, 16.0, self.theme.text, text);
        for (offset, sign, step) in [(136.0, "−", -1), (40.0, "+", 1)] {
            let button = Rect::new(self.mirror(r, r.x + r.w - offset, 40.0), r.y + 4.0, 40.0, 40.0);
            if self.tapped(button) {
                *value = value.saturating_add(step).clamp(*range.start(), *range.end());
            }
            self.rect(button, 20.0, self.theme.track);
            self.centered(button, 20.0, self.theme.text, sign);
        }
        let middle = Rect::new(self.mirror(r, r.x + r.w - 96.0, 56.0), r.y, 56.0, r.h);
        self.centered(middle, 16.0, self.theme.text, &value.to_string());
        before != *value
    }

    /// Busy, for an unknown length of time.
    pub fn spinner(&mut self) {
        let r = self.place(40.0);
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        for i in 0..10 {
            let angle = i as f32 / 10.0 * std::f32::consts::TAU;
            let fade = (i as f32 / 10.0 - self.time * 1.2).rem_euclid(1.0);
            let dot = Rect::new(cx + angle.cos() * 14.0 - 3.0, cy + angle.sin() * 14.0 - 3.0, 6.0, 6.0);
            self.rect(dot, 3.0, self.theme.accent.alpha(0.15 + 0.85 * fade));
        }
    }

    /// Pulsing placeholder lines for content that is still loading.
    pub fn skeleton(&mut self, lines: usize) {
        let pulse = 0.8 + 0.2 * (self.time * 4.0).sin();
        for line in 0..lines {
            let r = self.place(14.0);
            let w = if line + 1 == lines { r.w * 0.6 } else { r.w };
            let x = self.mirror(r, r.x, w);
            self.rect(Rect::new(x, r.y, w, r.h), 7.0, self.theme.track.alpha(pulse));
        }
    }

    fn header(&mut self, text: &str, value: &str, open: bool) -> bool {
        let r = self.place(ROW);
        let tapped = self.tapped(r);
        self.rect(r, 12.0, self.theme.track);
        self.leading(r, 14.0, 16.0, self.theme.text, text);
        let tail = format!("{value}  {}", if open { "▴" } else { "▾" });
        let (w, h) = self.platform.text_size(&tail, 15.0, None);
        let x = self.mirror(r, r.x + r.w - 14.0 - w, w);
        self.text(x, r.y + (r.h - h) / 2.0, 15.0, self.theme.muted, &tail);
        tapped
    }

    /// Content that unrolls below the previous widget when `open`.
    fn reveal(&mut self, key: &str, open: bool, content: impl FnOnce(&mut Ui)) {
        let shut = self.animate(key, if open { 1.0 } else { 0.0 });
        if !open && shut <= 0.001 {
            return;
        }
        let (top, clip, at) = (self.y, self.clip, self.draws.len());
        content(self);
        let full = self.y - top;
        let shown = (full * shut).max(0.0);
        if shut != 1.0 {
            let r = Rect::new(self.x, top, self.width, shown.min(full));
            self.draws.insert(at, Draw::Clip { x: r.x, y: r.y, w: r.w, h: r.h });
            self.draws.push(Draw::Unclip);
        }
        self.clip = clip;
        self.y = top + shown;
    }

    /// A heading that opens and closes a section.
    pub fn expander(&mut self, text: &str, content: impl FnOnce(&mut Ui)) {
        let key = self.key("expander", text);
        let mut open = self.state.open.contains(&key);
        if self.header(text, "", open) {
            open = !open;
            self.set_open(&key, open);
        }
        self.reveal(&key, open, content);
    }

    fn set_open(&mut self, key: &str, open: bool) {
        if open {
            self.state.open.insert(key.to_owned());
        } else {
            self.state.open.remove(key);
        }
    }

    /// Picks one of `options` from a list that drops down. Returns true when
    /// the choice changes.
    pub fn dropdown(&mut self, text: &str, selected: &mut usize, options: &[&str]) -> bool {
        let key = self.key("dropdown", text);
        let mut open = self.state.open.contains(&key);
        if self.header(text, options.get(*selected).copied().unwrap_or(""), open) {
            open = !open;
        }
        let before = *selected;
        let mut picked = false;
        self.reveal(&key, open, |ui| {
            for (i, option) in options.iter().enumerate() {
                if ui.list_item(option, *selected == i) {
                    *selected = i;
                    picked = true;
                }
            }
        });
        self.set_open(&key, open && !picked);
        before != *selected
    }

    /// A box over everything else while `open`. Tapping outside closes it.
    pub fn dialog(&mut self, title: &str, open: &mut bool, content: impl FnOnce(&mut Ui, &mut bool)) {
        if !*open {
            return;
        }
        self.modal_next = true;
        let key = format!("dialog/{title}");
        let height = self.state.heights.get(&key).copied();
        let w = (self.screen.0 - 2.0 * MARGIN).clamp(0.0, 420.0);
        let x = (self.screen.0 - w) / 2.0;
        let y = ((self.screen.1 - height.unwrap_or(200.0)) / 2.0).max(self.insets.1);
        let saved = (self.x, self.width, self.y, self.clip, self.interactive, self.in_panel);
        std::mem::swap(&mut self.draws, &mut self.top);

        let screen = Rect::new(0.0, 0.0, self.screen.0, self.screen.1);
        self.rect(screen, 0.0, Color::rgba(0, 0, 0, 0.55));
        let at = self.draws.len();
        (self.x, self.width, self.y) = (x + PAD, (w - 2.0 * PAD).max(0.0), y + PAD);
        (self.clip, self.interactive, self.in_panel, self.in_dialog) = (screen, true, true, true);
        self.heading(title);
        content(self, open);
        let h = self.y - y - GAP + PAD;
        let fill = Draw::Rect { x, y, w, h, radius: 22.0, blur: 0.0, color: self.theme.surface };
        self.draws.insert(at, fill);
        // Only once it has been seen: opening tap and first layout are not "outside".
        if height.is_some() && self.state.released && !Rect::new(x, y, w, h).contains(self.state.start) {
            if self.tapped(screen) {
                *open = false;
            }
        }
        self.state.heights.insert(key.clone(), h);
        let t = self.spring(&key, 0.0, 1.0);
        if t != 1.0 {
            transform(&mut self.draws, 0.0, 0.0, t.clamp(0.0, 1.0));
            transform(&mut self.draws[at..], 0.0, (1.0 - t) * 40.0, 1.0);
        }
        if !*open {
            self.state.heights.remove(&key);
        }

        self.in_dialog = false;
        std::mem::swap(&mut self.draws, &mut self.top);
        (self.x, self.width, self.y, self.clip, self.interactive, self.in_panel) = saved;
    }

    /// A short message near the bottom that goes away by itself.
    pub fn toast(&mut self, text: &str) {
        self.state.toast = Some((text.to_owned(), self.time + TOAST));
        self.state.springs.remove("toast");
    }

    pub(crate) fn finish_toast(&mut self) {
        let Some((text, until)) = self.state.toast.clone() else { return };
        let leaving = self.time >= until;
        let t = self.spring("toast", 0.0, if leaving { 0.0 } else { 1.0 });
        if leaving && t <= 0.01 {
            self.state.toast = None;
            return;
        }
        let limit = (self.screen.0 - 4.0 * MARGIN).max(1.0);
        let natural = self.platform.text_size(&text, 15.0, None).0;
        let width = natural.min(limit);
        let h = self.platform.text_size(&text, 15.0, Some(width + 1.0)).1;
        let (w, h) = (width + 2.0 * PAD, h + 24.0);
        let x = (self.screen.0 - w) / 2.0;
        let y = self.screen.1 - self.insets.3 - h - 24.0;
        let at = self.draws.len();
        self.rect(Rect::new(x, y, w, h), 14.0, self.theme.text);
        let (rtl, color) = (self.rtl, self.theme.background);
        let width = Some(width + 1.0);
        self.draws.push(Draw::Text { x: x + PAD, y: y + 12.0, size: 15.0, width, rtl, color, text });
        if t != 1.0 {
            transform(&mut self.draws[at..], 0.0, (1.0 - t) * 30.0, t.clamp(0.0, 1.0));
        }
    }
}
