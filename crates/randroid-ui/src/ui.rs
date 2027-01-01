//! Frame state, gestures and layout. Everything here is in dp and has no
//! platform dependency.

use crate::motion::Spring;
use crate::{Color, Image, Motion, Theme};
use randroid::{Event, InputKind, Insets, TextInput, Touch};
use std::collections::{HashMap, HashSet};

/// Finger travel before a press becomes a drag.
const SLOP: f32 = 8.0;
pub(crate) const MARGIN: f32 = 20.0;
const MAX_WIDTH: f32 = 960.0;
pub(crate) const GAP: f32 = 12.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// One primitive for the renderer, in dp.
#[derive(Debug, Clone, PartialEq)]
pub enum Draw {
    /// A rounded rectangle. `blur` softens the edge, for shadows.
    Rect { x: f32, y: f32, w: f32, h: f32, radius: f32, blur: f32, color: Color },
    /// Text with its top left corner at `x`, `y`. With `width` it wraps.
    Text { x: f32, y: f32, size: f32, width: Option<f32>, rtl: bool, color: Color, text: String },
    Image { x: f32, y: f32, w: f32, h: f32, radius: f32, alpha: f32, image: Image },
    /// Limits drawing to a rectangle until the matching `Unclip`.
    Clip { x: f32, y: f32, w: f32, h: f32 },
    Unclip,
}

/// What the layout needs to know from the system.
pub trait Platform {
    /// Size of the text, wrapped to `width` if given.
    fn text_size(&self, text: &str, size: f32, width: Option<f32>) -> (f32, f32);
    /// Cursor position at byte `index` of a single line.
    fn caret_x(&self, text: &str, size: f32, index: usize) -> f32;
    fn index_at(&self, text: &str, size: f32, x: f32) -> usize;
    /// In pixels.
    fn image_size(&self, image: &Image) -> (f32, f32);
}

#[derive(Debug, Clone, Copy)]
pub struct Input {
    /// Window size in pixels.
    pub width: f32,
    pub height: f32,
    /// Pixels per dp.
    pub density: f32,
    pub insets: Insets,
    pub dark: bool,
    pub rtl: bool,
    /// Seconds from any fixed start, for animation.
    pub time: f32,
}

/// What the text fields want from the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub enum InputRequest {
    Start { text: String, cursor: usize, kind: InputKind },
    SetText(String),
    SetCursor(String, usize),
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Gesture {
    #[default]
    None,
    /// Down, but not yet moved far enough to tell what it is.
    Pending,
    Scrolling,
    /// Moving sideways: sliders and the drawer care.
    Sliding,
}

#[derive(Default)]
pub(crate) struct Scroll {
    pub offset: f32,
    velocity: f32,
    pub max: f32,
    /// The user left it at the end.
    pub at_end: bool,
}

pub(crate) struct Focus {
    pub id: String,
    /// The value as last agreed with the keyboard.
    pub synced: String,
    pub cursor: usize,
}

/// What survives between frames.
#[derive(Default)]
pub struct UiState {
    pub(crate) gesture: Gesture,
    pointer: Option<i32>,
    pub(crate) start: (f32, f32),
    pub(crate) position: (f32, f32),
    pub(crate) released: bool,
    /// Mouse wheel this frame: where, and how far in dp.
    wheel: Option<((f32, f32), f32)>,
    /// Vertical finger movement this frame.
    drag: f32,
    pub(crate) scrolls: HashMap<String, Scroll>,
    /// Heights of bottom panels, measured last frame.
    pub(crate) heights: HashMap<String, f32>,
    pub(crate) sidebars_width: f32,
    pub(crate) drawer_open: bool,
    /// A sideways drag last frame belonged to a slider.
    pub(crate) slider_used: bool,
    pub(crate) focus: Option<Focus>,
    /// Set by the host before each frame while a field has focus.
    pub keyboard: Option<TextInput>,
    /// Drained by the host after each frame.
    pub requests: Vec<InputRequest>,
    /// Override the system theme and writing direction when set.
    pub dark: Option<bool>,
    pub rtl: Option<bool>,
    pub(crate) motion: Motion,
    pub(crate) springs: HashMap<String, Spring>,
    pub(crate) frame: u64,
    time: f32,
    /// Expanders and dropdowns that are open.
    pub(crate) open: HashSet<String>,
    /// A dialog was up last frame.
    pub(crate) modal: bool,
    /// Text and when it leaves.
    pub(crate) toast: Option<(String, f32)>,
}

impl UiState {
    /// True while a text field has focus.
    pub fn editing(&self) -> bool {
        self.focus.is_some()
    }

    fn handle(&mut self, events: &[Event], density: f32) {
        // A gesture that ended last frame is over now.
        if self.released {
            self.released = false;
            self.gesture = Gesture::None;
        }
        self.drag = 0.0;
        self.wheel = None;
        for event in events {
            if let &Event::Scroll { x, y, dy, .. } = event {
                let total = self.wheel.map_or(0.0, |w| w.1) - dy * 48.0;
                self.wheel = Some(((x / density, y / density), total));
            }
            let &Event::Touch { kind, id, x, y } = event else { continue };
            let at = (x / density, y / density);
            if kind == Touch::Down && self.pointer.is_none() {
                self.pointer = Some(id);
                self.start = at;
                self.position = at;
                self.gesture = Gesture::Pending;
                self.released = false;
                self.scrolls.values_mut().for_each(|s| s.velocity = 0.0);
                continue;
            }
            if self.pointer != Some(id) {
                continue;
            }
            let (dx, dy) = (at.0 - self.start.0, at.1 - self.start.1);
            if self.gesture == Gesture::Pending && dx.hypot(dy) > SLOP {
                self.gesture = if dy.abs() > dx.abs() { Gesture::Scrolling } else { Gesture::Sliding };
            }
            if self.gesture == Gesture::Scrolling {
                self.drag += self.position.1 - at.1;
            }
            self.position = at;
            match kind {
                Touch::Up => {
                    self.pointer = None;
                    self.released = true;
                }
                Touch::Cancel => {
                    self.pointer = None;
                    self.gesture = Gesture::None;
                }
                _ => {}
            }
        }
    }

    /// Moves a scrolling region and returns its offset.
    pub(crate) fn scroll(&mut self, id: &str, area: Rect, interactive: bool) -> f32 {
        let dragged = self.gesture == Gesture::Scrolling && interactive && area.contains(self.start);
        let drag = self.drag;
        let wheel = self.wheel.filter(|(at, _)| interactive && area.contains(*at)).map_or(0.0, |w| w.1);
        let scroll = self.scrolls.entry(id.to_owned()).or_insert_with(|| Scroll { at_end: true, ..Default::default() });
        if dragged {
            scroll.offset += drag;
            scroll.velocity = drag;
        } else {
            // Coast after a flick.
            scroll.offset += scroll.velocity;
            scroll.velocity *= 0.95;
        }
        scroll.offset = (scroll.offset + wheel).clamp(0.0, scroll.max);
        scroll.offset
    }
}

/// Builds one frame.
pub struct Ui<'a> {
    pub theme: Theme,
    pub(crate) events: Vec<Event>,
    pub(crate) input: Input,
    pub(crate) state: &'a mut UiState,
    pub(crate) platform: &'a dyn Platform,
    pub(crate) draws: Vec<Draw>,
    /// The drawer, drawn above everything else.
    pub(crate) overlay: Vec<Draw>,
    pub(crate) rtl: bool,
    /// Left edge and width of the current column.
    pub(crate) x: f32,
    pub(crate) width: f32,
    /// Where the next widget goes.
    pub(crate) y: f32,
    /// Taps outside this are ignored.
    pub(crate) clip: Rect,
    pub(crate) interactive: bool,
    pub(crate) screen: (f32, f32),
    pub(crate) insets: (f32, f32, f32, f32),
    /// What the panels have left over.
    pub(crate) area: Rect,
    pub(crate) in_panel: bool,
    /// Set once the first widget outside any panel is placed.
    content: Option<f32>,
    stick: bool,
    pub(crate) drawer_was_open: bool,
    pub(crate) drawer_mode: bool,
    pub(crate) drawer_width: f32,
    pub(crate) sidebars_width: f32,
    pub(crate) consumed: bool,
    pub(crate) slider_used: bool,
    pub(crate) focus_seen: bool,
    pub(crate) time: f32,
    pub(crate) dt: f32,
    pub(crate) repeats: HashMap<String, u32>,
    /// Drawn above the drawer: dialogs.
    pub(crate) top: Vec<Draw>,
    pub(crate) in_dialog: bool,
    pub(crate) modal_next: bool,
}

impl<'a> Ui<'a> {
    pub fn new(state: &'a mut UiState, platform: &'a dyn Platform, input: Input, events: &[Event]) -> Self {
        let d = input.density.max(0.1);
        state.handle(events, d);
        state.frame += 1;
        let dt = (input.time - state.time).clamp(0.0, 0.05);
        state.time = input.time;
        let screen = (input.width / d, input.height / d);
        let i = input.insets;
        let insets = (i.left as f32 / d, i.top as f32 / d, i.right as f32 / d, i.bottom as f32 / d);
        let area = Rect::new(
            insets.0,
            insets.1,
            (screen.0 - insets.0 - insets.2).max(0.0),
            (screen.1 - insets.1 - insets.3).max(0.0),
        );
        let drawer_mode = state.sidebars_width > 0.0 && area.w - state.sidebars_width < 360.0;
        state.drawer_open &= drawer_mode;
        let drawer_was_open = state.drawer_open;
        let theme = if state.dark.unwrap_or(input.dark) { Theme::dark() } else { Theme::light() };
        Ui {
            theme,
            events: events.to_vec(),
            input,
            rtl: state.rtl.unwrap_or(input.rtl),
            platform,
            draws: Vec::new(),
            overlay: Vec::new(),
            x: area.x,
            width: area.w,
            y: area.y,
            clip: area,
            interactive: !drawer_was_open,
            screen,
            insets,
            area,
            in_panel: false,
            content: None,
            stick: false,
            drawer_was_open,
            drawer_mode,
            drawer_width: 0.0,
            sidebars_width: 0.0,
            consumed: false,
            slider_used: false,
            focus_seen: false,
            time: input.time,
            dt,
            repeats: HashMap::new(),
            top: Vec::new(),
            in_dialog: false,
            modal_next: false,
            state,
        }
    }

    /// Called before anything is placed outside a panel.
    pub(crate) fn ensure_content(&mut self) {
        if self.in_panel || self.content.is_some() {
            return;
        }
        let area = self.area;
        let interactive = !self.drawer_was_open;
        let offset = self.state.scroll("content", area, interactive && !self.state.modal);
        let usable = (area.w - 2.0 * MARGIN).max(0.0);
        self.width = usable.min(MAX_WIDTH);
        self.x = area.x + MARGIN + (usable - self.width) / 2.0;
        self.y = area.y + MARGIN - offset;
        self.clip = area;
        self.interactive = interactive;
        self.content = Some(offset);
        self.draws.push(Draw::Clip { x: area.x, y: area.y, w: area.w, h: area.h });
    }

    /// Keeps the content at its end as it grows, like a chat, unless the user
    /// has scrolled up.
    pub fn stick_to_bottom(&mut self) {
        self.stick = true;
    }

    /// Finishes the frame, returning what to draw.
    pub fn finish(mut self) -> Vec<Draw> {
        if let Some(offset) = self.content {
            let height = self.y + offset - self.area.y - GAP + MARGIN;
            let max = (height - self.area.h).max(0.0);
            let scroll = self.state.scrolls.entry("content".into()).or_default();
            // Measured against last frame's end, before the content grew.
            scroll.at_end = scroll.offset >= scroll.max - 2.0;
            if self.stick && scroll.at_end {
                scroll.offset = max;
            }
            scroll.max = max;
            self.draws.push(Draw::Unclip);
        }
        if !self.state.modal {
            self.finish_drawer();
        } else {
            self.state.sidebars_width = self.sidebars_width;
        }

        let tap = self.state.released && self.state.gesture == Gesture::Pending;
        // Tapping empty space, or losing the field, puts the keyboard away.
        let covered = self.state.drawer_open;
        if self.state.focus.is_some() && (!self.focus_seen || covered || (tap && !self.consumed)) {
            self.state.focus = None;
            self.state.requests.push(InputRequest::Stop);
        }
        // Keep content from showing through the status bar.
        if self.insets.1 > 0.0 && self.content.is_some() && self.area.y <= self.insets.1 {
            let color = self.theme.background;
            let (x, w, h) = (self.area.x, self.area.w, self.insets.1);
            self.draws.push(Draw::Rect { x, y: 0.0, w, h, radius: 0.0, blur: 0.0, color });
        }
        self.draws.append(&mut self.overlay);
        self.draws.append(&mut self.top);
        self.finish_toast();
        self.state.modal = self.modal_next;
        self.state.slider_used = self.slider_used;
        let frame = self.state.frame;
        self.state.springs.retain(|_, s| s.seen == frame);
        self.draws
    }

    /// Width available to the current column, in dp.
    pub fn width(&self) -> f32 {
        if self.content.is_none() && !self.in_panel {
            (self.area.w - 2.0 * MARGIN).clamp(0.0, MAX_WIDTH)
        } else {
            self.width
        }
    }

    /// The input of this frame, for keys, gestures and anything the widgets
    /// do not handle.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn is_dark(&self) -> bool {
        self.theme.dark
    }

    /// Overrides the system theme from the next frame on.
    pub fn set_dark(&mut self, dark: bool) {
        self.state.dark = Some(dark);
    }

    pub fn is_rtl(&self) -> bool {
        self.rtl
    }

    /// Mirrors the layout from the next frame on. Text direction is always
    /// worked out from the text itself.
    pub fn set_rtl(&mut self, rtl: bool) {
        self.state.rtl = Some(rtl);
    }

    /// Reserves a row of height `h` across the current column.
    pub(crate) fn place(&mut self, h: f32) -> Rect {
        self.ensure_content();
        let rect = Rect::new(self.x, self.y, self.width, h);
        self.y += h + GAP;
        rect
    }

    /// Flips a span `w` wide at `x` within `outer` for right-to-left layouts.
    pub(crate) fn mirror(&self, outer: Rect, x: f32, w: f32) -> f32 {
        if self.rtl {
            outer.x + outer.x + outer.w - x - w
        } else {
            x
        }
    }

    pub(crate) fn rect(&mut self, r: Rect, radius: f32, color: Color) {
        self.draws.push(Draw::Rect { x: r.x, y: r.y, w: r.w, h: r.h, radius, blur: 0.0, color });
    }

    pub(crate) fn text(&mut self, x: f32, y: f32, size: f32, color: Color, text: &str) {
        self.draws.push(Draw::Text { x, y, size, width: None, rtl: false, color, text: text.to_owned() });
    }

    pub(crate) fn can_touch(&self, r: Rect) -> bool {
        let covered = self.state.modal && !self.in_dialog;
        !covered && self.interactive && r.contains(self.state.start) && self.clip.contains(self.state.start)
    }

    /// The finger is down on `r` and has not turned into a drag.
    pub(crate) fn pressing(&self, r: Rect) -> bool {
        self.state.gesture == Gesture::Pending && !self.state.released && self.can_touch(r)
    }

    pub(crate) fn tapped(&mut self, r: Rect) -> bool {
        let tapped = self.state.released
            && self.state.gesture == Gesture::Pending
            && self.can_touch(r)
            && r.contains(self.state.position);
        self.consumed |= tapped;
        tapped
    }

    /// Lays `count` items out in as many columns as fit, each at least
    /// `min_width` dp wide. On a phone that is usually one; wider screens get
    /// more.
    pub fn grid(&mut self, min_width: f32, count: usize, mut item: impl FnMut(&mut Ui, usize)) {
        if count == 0 {
            return;
        }
        self.ensure_content();
        let fit = ((self.width + GAP) / (min_width + GAP)).floor() as usize;
        let columns = fit.clamp(1, count);
        let widths = vec![0.0; columns];
        for row in 0..count.div_ceil(columns) {
            let first = row * columns;
            self.columns(&widths, |ui, column| {
                if first + column < count {
                    item(ui, first + column);
                }
            });
        }
    }

    /// Places widgets side by side. Each entry of `widths` is a column in dp,
    /// with 0 meaning an equal share of what is left.
    pub fn columns(&mut self, widths: &[f32], mut item: impl FnMut(&mut Ui, usize)) {
        self.ensure_content();
        let (x, width, top) = (self.x, self.width, self.y);
        let fixed: f32 = widths.iter().sum();
        let flexible = widths.iter().filter(|&&w| w == 0.0).count().max(1);
        let gaps = GAP * widths.len().saturating_sub(1) as f32;
        let share = ((width - fixed - gaps) / flexible as f32).max(0.0);
        let outer = Rect::new(x, top, width, 0.0);
        let (mut at, mut bottom) = (x, top);
        for (i, &w) in widths.iter().enumerate() {
            let w = if w == 0.0 { share } else { w };
            self.x = self.mirror(outer, at, w);
            self.width = w;
            self.y = top;
            item(self, i);
            bottom = bottom.max(self.y);
            at += w + GAP;
        }
        self.x = x;
        self.width = width;
        self.y = bottom;
    }
}
