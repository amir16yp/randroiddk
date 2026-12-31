use crate::ui::{Gesture, Rect, GAP};
use crate::{Color, Draw, Image, Ui};
use std::ops::RangeInclusive;

const PAD: f32 = 18.0;
const CONTROL: f32 = 48.0; // Android's minimum touch target

impl Ui<'_> {
    fn paragraph(&mut self, text: &str, size: f32, color: Color) {
        self.ensure_content();
        let (_, h) = self.platform.text_size(text, size, Some(self.width));
        let r = self.place(h);
        let (width, rtl) = (Some(r.w), self.rtl);
        self.draws.push(Draw::Text { x: r.x, y: r.y, size, width, rtl, color, text: text.to_owned() });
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
        self.ensure_content();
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

    /// Text centred in `r`.
    pub(crate) fn centered(&mut self, r: Rect, size: f32, color: Color, text: &str) {
        let (w, h) = self.platform.text_size(text, size, None);
        self.text(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, size, color, text);
    }

    fn button_with(&mut self, text: &str, fill: Color, ink: Color) -> bool {
        let r = self.place(CONTROL);
        let pressed = self.pressing(r);
        let tapped = self.tapped(r);
        // Sinks a little under the finger.
        let key = self.key("button", text);
        let down = pressed || (tapped && self.motion() != crate::Motion::Off);
        let sink = self.animate(&key, if down { 1.0 } else { 0.0 }) * 3.0;
        let drawn = if self.motion() == crate::Motion::Off {
            r
        } else {
            Rect::new(r.x + sink, r.y + sink / 2.0, r.w - 2.0 * sink, r.h - sink)
        };
        self.rect(drawn, CONTROL / 2.0, fill);
        if pressed {
            self.rect(drawn, CONTROL / 2.0, ink.alpha(0.18));
        }
        self.centered(r, 16.0, ink, text);
        tapped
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
        let (w, h) = self.platform.text_size(text, 16.0, None);
        let x = self.mirror(r, r.x, w);
        self.text(x, r.y + (r.h - h) / 2.0, 16.0, self.theme.text, text);
        let track = Rect::new(self.mirror(r, r.x + r.w - 52.0, 52.0), r.y + 9.0, 52.0, 30.0);
        let (fill, knob) = if *on {
            (self.theme.accent, self.theme.on_accent)
        } else {
            (self.theme.track, self.theme.muted)
        };
        self.rect(track, 15.0, fill);
        let key = self.key("toggle", text);
        let slide = self.animate(&key, if *on { 1.0 } else { 0.0 });
        let x = self.mirror(track, track.x + 3.0 + 22.0 * slide, 24.0);
        self.rect(Rect::new(x, track.y + 3.0, 24.0, 24.0), 12.0, knob);
        changed
    }

    /// Drag sideways, or tap. Returns true when the value changes.
    pub fn slider(&mut self, value: &mut f32, range: RangeInclusive<f32>) -> bool {
        let r = self.place(CONTROL);
        let (lo, hi) = (*range.start(), *range.end());
        let grabbed = self.can_touch(r);
        self.slider_used |= grabbed;
        let dragging = self.state.gesture == Gesture::Sliding && grabbed;
        let before = *value;
        let travel = (r.w - 26.0).max(1.0);
        if dragging || self.tapped(r) {
            let mut t = ((self.state.position.0 - r.x - 13.0) / travel).clamp(0.0, 1.0);
            if self.rtl {
                t = 1.0 - t;
            }
            *value = lo + t * (hi - lo);
        }
        let t = if hi > lo { ((*value - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
        let middle = r.y + r.h / 2.0;
        self.rect(Rect::new(r.x, middle - 3.0, r.w, 6.0), 3.0, self.theme.track);
        let filled = 13.0 + t * travel;
        let x = self.mirror(r, r.x, filled);
        self.rect(Rect::new(x, middle - 3.0, filled, 6.0), 3.0, self.theme.accent);
        let x = self.mirror(r, r.x + t * travel, 26.0);
        self.rect(Rect::new(x, middle - 13.0, 26.0, 26.0), 13.0, self.theme.accent);
        *value != before
    }

    /// A bar filled to `fraction` (0..=1).
    pub fn progress(&mut self, fraction: f32) {
        let r = self.place(8.0);
        self.rect(r, 4.0, self.theme.track);
        let key = self.key("progress", "");
        let w = r.w * self.animate(&key, fraction.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        if w > 0.0 {
            let x = self.mirror(r, r.x, w);
            self.rect(Rect::new(x, r.y, w, r.h), 4.0, self.theme.accent);
        }
    }

    /// A picture, as wide as the column but no larger than its own pixels
    /// shown one per dp.
    pub fn image(&mut self, image: &Image) {
        self.ensure_content();
        let (w, h) = self.platform.image_size(image);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let width = self.width.min(w);
        let r = self.place(width * h / w);
        let x = self.mirror(r, r.x, width);
        let image = image.clone();
        self.draws.push(Draw::Image { x, y: r.y, w: width, h: r.h, radius: 14.0, alpha: 1.0, image });
    }

    /// A circle showing the first letter of `name`, or a picture. Returns true
    /// when tapped; `selected` squares it off, Discord style.
    pub fn avatar(&mut self, name: &str, color: Color, picture: Option<&Image>, selected: bool) -> bool {
        let r = self.place(CONTROL);
        let spot = Rect::new(r.x + (r.w - CONTROL) / 2.0, r.y, CONTROL, CONTROL);
        let key = self.key("avatar", name);
        let radius = self.animate(&key, if selected { 16.0 } else { 24.0 });
        self.draw_avatar(spot, name, color, picture, radius);
        self.tapped(spot)
    }

    fn draw_avatar(&mut self, r: Rect, name: &str, color: Color, picture: Option<&Image>, radius: f32) {
        match picture {
            Some(image) => {
                let image = image.clone();
                self.draws.push(Draw::Image { x: r.x, y: r.y, w: r.w, h: r.h, radius, alpha: 1.0, image });
            }
            None => {
                self.rect(r, radius, color);
                let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
                self.centered(r, r.w * 0.42, Color::rgb(255, 255, 255), &initial);
            }
        }
    }

    /// A row in a list, such as a channel. Returns true when tapped.
    pub fn list_item(&mut self, text: &str, selected: bool) -> bool {
        let r = self.place(44.0);
        if selected || self.pressing(r) {
            self.rect(r, 10.0, self.theme.accent.alpha(0.18));
        }
        let color = if selected { self.theme.text } else { self.theme.muted };
        let (w, h) = self.platform.text_size(text, 16.0, None);
        let x = self.mirror(r, r.x + 12.0, w);
        self.text(x, r.y + (r.h - h) / 2.0, 16.0, color, text);
        self.tapped(r)
    }

    /// A chat message: avatar, sender and wrapped text.
    pub fn message(&mut self, sender: &str, color: Color, picture: Option<&Image>, text: &str) {
        self.ensure_content();
        let width = (self.width - 52.0).max(1.0);
        let name_height = self.platform.text_size(sender, 14.0, None).1;
        let body_height = self.platform.text_size(text, 16.0, Some(width)).1;
        let r = self.place((name_height + body_height + 2.0).max(40.0));
        let avatar = Rect::new(self.mirror(r, r.x, 40.0), r.y, 40.0, 40.0);
        self.draw_avatar(avatar, sender, color, picture, 20.0);
        let x = self.mirror(r, r.x + 52.0, width);
        let name_width = self.platform.text_size(sender, 14.0, None).0;
        let name_x = self.mirror(r, r.x + 52.0, name_width);
        self.text(name_x, r.y, 14.0, color, sender);
        let (y, rtl, color) = (r.y + name_height + 2.0, self.rtl, self.theme.text);
        self.draws.push(Draw::Text { x, y, size: 16.0, width: Some(width), rtl, color, text: text.to_owned() });
    }

    /// A row of tabs, as in a navigation bar. Returns true when it changes.
    pub fn tabs(&mut self, selected: &mut usize, names: &[&str]) -> bool {
        let before = *selected;
        let widths = vec![0.0; names.len()];
        self.ensure_content();
        let count = names.len().max(1) as f32;
        let w = (self.width - GAP * (count - 1.0)) / count;
        let row = Rect::new(self.x, self.y, self.width, CONTROL);
        let key = self.key("tabs", names.first().copied().unwrap_or(""));
        let at = self.animate(&key, *selected as f32);
        let x = self.mirror(row, row.x + at * (w + GAP), w);
        self.rect(Rect::new(x, row.y, w, CONTROL), CONTROL / 2.0, self.theme.accent.alpha(0.18));
        self.columns(&widths, |ui, i| {
            let r = ui.place(CONTROL);
            let on = *selected == i;
            let color = if on { ui.theme.text } else { ui.theme.muted };
            ui.centered(r, 14.0, color, names[i]);
            if ui.tapped(r) {
                *selected = i;
            }
        });
        before != *selected
    }
}
