use crate::ui::{Focus, Rect};
use crate::{Draw, InputKind, InputRequest, Ui};

const HEIGHT: f32 = 48.0;
const PAD: f32 = 18.0;
const SIZE: f32 = 16.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FieldResponse {
    pub changed: bool,
    /// Enter was pressed.
    pub submitted: bool,
}

/// Whether the first letter belongs to a right-to-left script.
fn starts_rtl(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| matches!(c as u32, 0x0590..=0x08ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff | 0x10800..=0x10fff | 0x1e800..=0x1efff))
}

impl Ui<'_> {
    /// A single line of editable text in any script. `id` tells fields apart.
    pub fn text_field(&mut self, id: &str, value: &mut String, placeholder: &str) -> FieldResponse {
        self.text_field_kind(id, value, placeholder, InputKind::Text)
    }

    pub fn text_field_kind(&mut self, id: &str, value: &mut String, placeholder: &str, kind: InputKind) -> FieldResponse {
        let r = self.place(HEIGHT);
        let mut response = FieldResponse::default();
        let mut focused = self.state.focus.as_ref().is_some_and(|f| f.id == id);

        // Take in what the keyboard typed, unless the app changed the value.
        if focused {
            self.focus_seen = true;
            if let Some(focus) = &mut self.state.focus {
                if focus.synced != *value {
                    focus.synced = value.clone();
                    focus.cursor = value.len();
                    self.state.keyboard = None;
                    self.state.requests.push(InputRequest::SetText(value.clone()));
                } else if let Some(input) = self.state.keyboard.take() {
                    response.submitted = input.submitted;
                    response.changed = input.text != *value;
                    focus.cursor = input.cursor.min(input.text.len());
                    *value = input.text;
                    focus.synced = value.clone();
                }
            }
        }

        // What is on screen, and where the cursor falls in it.
        let secret = kind == InputKind::Password;
        let shown = if secret { "•".repeat(value.chars().count()) } else { value.clone() };
        let to_shown = |byte: usize| if secret { value[..byte].chars().count() * "•".len() } else { byte };
        let inner = Rect::new(r.x + PAD, r.y, (r.w - 2.0 * PAD).max(0.0), r.h);
        let (text_width, _) = self.platform.text_size(&shown, SIZE, None);
        let right = if shown.is_empty() { self.rtl } else { starts_rtl(&shown) };
        let mut origin = if right { inner.x + inner.w - text_width } else { inner.x };
        let cursor = self.state.focus.as_ref().filter(|_| focused).map_or(value.len(), |f| f.cursor);
        let caret = self.platform.caret_x(&shown, SIZE, to_shown(cursor));
        // Long lines slide to keep the cursor in view.
        if focused && text_width > inner.w {
            let at = origin + caret;
            origin += at.clamp(inner.x, inner.x + inner.w) - at;
        }

        if self.tapped(r) {
            let index = self.platform.index_at(&shown, SIZE, self.state.position.0 - origin);
            let index = if secret {
                value.char_indices().nth(index / "•".len()).map_or(value.len(), |(i, _)| i)
            } else {
                index.min(value.len())
            };
            if focused {
                self.state.requests.push(InputRequest::SetCursor(value.clone(), index));
            } else {
                self.state.requests.push(InputRequest::Start { text: value.clone(), cursor: index, kind });
                self.state.keyboard = None;
            }
            self.state.focus = Some(Focus { id: id.to_owned(), synced: value.clone(), cursor: index });
            self.focus_seen = true;
            focused = true;
        }

        let border = if focused { self.theme.accent } else { self.theme.outline };
        self.rect(r, HEIGHT / 2.0, border);
        let fill = Rect::new(r.x + 1.5, r.y + 1.5, r.w - 3.0, r.h - 3.0);
        self.rect(fill, HEIGHT / 2.0, self.theme.background);

        self.draws.push(Draw::Clip { x: inner.x, y: inner.y, w: inner.w + 2.0, h: inner.h });
        let line = self.platform.text_size("Ag", SIZE, None).1;
        let y = r.y + (r.h - line) / 2.0;
        if shown.is_empty() {
            let width = self.platform.text_size(placeholder, SIZE, None).0;
            let x = if self.rtl { inner.x + inner.w - width } else { inner.x };
            self.text(x, y, SIZE, self.theme.muted, placeholder);
        } else {
            self.text(origin, y, SIZE, self.theme.text, &shown);
        }
        if focused {
            let caret = self.platform.caret_x(&shown, SIZE, to_shown(self.state.focus.as_ref().map_or(0, |f| f.cursor)));
            let x = if shown.is_empty() && right { inner.x + inner.w } else { origin + caret };
            self.rect(Rect::new(x.clamp(inner.x, inner.x + inner.w), y, 2.0, line), 1.0, self.theme.accent);
        }
        self.draws.push(Draw::Unclip);

        // Scroll the field above the keyboard.
        if focused && !self.in_panel {
            let hidden = r.y + r.h + 8.0 - (self.clip.y + self.clip.h);
            if hidden > 0.0 {
                if let Some(scroll) = self.state.scrolls.get_mut("content") {
                    scroll.offset += hidden;
                }
            }
        }
        response
    }
}
