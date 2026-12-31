//! Frame state, gestures and layout. Everything here is in dp and has no
//! platform dependency.

use crate::{Color, Theme};
use randroid::{Event, Insets, Touch};

/// Finger travel before a press becomes a drag.
const SLOP: f32 = 8.0;
const MARGIN: f32 = 20.0;
const MAX_WIDTH: f32 = 960.0;
pub(crate) const GAP: f32 = 12.0;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// One primitive for the renderer, in dp.
#[derive(Debug, Clone, PartialEq)]
pub enum Draw {
    /// A rounded rectangle. `blur` softens the edge, for shadows.
    Rect { x: f32, y: f32, w: f32, h: f32, radius: f32, blur: f32, color: Color },
    /// A single line of text with `y` at the top of the line box.
    Text { x: f32, y: f32, size: f32, color: Color, text: String },
}

pub trait TextMeasure {
    fn width(&self, text: &str, size: f32) -> f32;
}

#[derive(Debug, Clone, Copy)]
pub struct Input {
    /// Window size in pixels.
    pub width: f32,
    pub height: f32,
    /// Pixels per dp.
    pub density: f32,
    pub insets: Insets,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Gesture {
    #[default]
    None,
    /// Down, but not yet moved far enough to tell what it is.
    Pending,
    Scrolling,
    /// Moving sideways, which only sliders care about.
    Sliding,
}

/// What survives between frames.
#[derive(Default)]
pub struct UiState {
    pub(crate) gesture: Gesture,
    pointer: Option<i32>,
    pub(crate) start: (f32, f32),
    pub(crate) position: (f32, f32),
    pub(crate) released: bool,
    scroll: f32,
    velocity: f32,
    max_scroll: f32,
    /// Overrides the system theme when set.
    pub dark: Option<bool>,
}

impl UiState {
    fn handle(&mut self, events: &[Event], density: f32) {
        // A gesture that ended last frame is over now.
        if self.released {
            self.released = false;
            self.gesture = Gesture::None;
        }
        let mut scrolled = 0.0;
        for &Event::Touch { kind, id, x, y } in events {
            let at = (x / density, y / density);
            if kind == Touch::Down && self.pointer.is_none() {
                self.pointer = Some(id);
                self.start = at;
                self.position = at;
                self.velocity = 0.0;
                self.gesture = Gesture::Pending;
                self.released = false;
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
                scrolled += self.position.1 - at.1;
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
        if self.gesture == Gesture::Scrolling {
            self.scroll += scrolled;
            self.velocity = scrolled;
        } else {
            // Coast after a flick.
            self.scroll += self.velocity;
            self.velocity *= 0.95;
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);
    }
}

/// Builds one frame.
pub struct Ui<'a> {
    pub theme: Theme,
    pub(crate) state: &'a mut UiState,
    pub(crate) font: &'a dyn TextMeasure,
    pub(crate) draws: Vec<Draw>,
    /// Left edge and width of the current column.
    pub(crate) x: f32,
    pub(crate) width: f32,
    /// Where the next widget goes.
    pub(crate) y: f32,
    screen: (f32, f32),
    top: f32,
    bottom: f32,
}

impl<'a> Ui<'a> {
    pub fn new(
        state: &'a mut UiState,
        font: &'a dyn TextMeasure,
        input: Input,
        system_dark: bool,
        events: &[Event],
    ) -> Self {
        let d = input.density.max(0.1);
        state.handle(events, d);
        let screen = (input.width / d, input.height / d);
        let (left, right) = (input.insets.left as f32 / d, input.insets.right as f32 / d);
        let (top, bottom) = (input.insets.top as f32 / d, input.insets.bottom as f32 / d);
        let usable = (screen.0 - left - right - 2.0 * MARGIN).max(0.0);
        let width = usable.min(MAX_WIDTH);
        let theme = if state.dark.unwrap_or(system_dark) { Theme::dark() } else { Theme::light() };
        let y = top + MARGIN - state.scroll;
        Ui {
            theme,
            state,
            font,
            draws: Vec::new(),
            x: left + MARGIN + (usable - width) / 2.0,
            width,
            y,
            screen,
            top,
            bottom,
        }
    }

    /// Finishes the frame, returning what to draw.
    pub fn finish(mut self) -> Vec<Draw> {
        let content = self.y + self.state.scroll + MARGIN - GAP + self.bottom;
        self.state.max_scroll = (content - self.screen.1).max(0.0);
        // Keep scrolled content from showing through the status bar.
        if self.top > 0.0 {
            let (w, h, color) = (self.screen.0, self.top, self.theme.background);
            self.draws.push(Draw::Rect { x: 0.0, y: 0.0, w, h, radius: 0.0, blur: 0.0, color });
        }
        self.draws
    }

    /// Width available to the current column, in dp.
    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn is_dark(&self) -> bool {
        self.theme.dark
    }

    /// Overrides the system theme from the next frame on.
    pub fn set_dark(&mut self, dark: bool) {
        self.state.dark = Some(dark);
    }

    /// Reserves a full-width row of height `h`.
    pub(crate) fn place(&mut self, h: f32) -> Rect {
        let rect = Rect { x: self.x, y: self.y, w: self.width, h };
        self.y += h + GAP;
        rect
    }

    pub(crate) fn rect(&mut self, r: Rect, radius: f32, color: Color) {
        self.draws.push(Draw::Rect { x: r.x, y: r.y, w: r.w, h: r.h, radius, blur: 0.0, color });
    }

    /// The finger is down on `r` and has not turned into a drag.
    pub(crate) fn pressing(&self, r: Rect) -> bool {
        self.state.gesture == Gesture::Pending && !self.state.released && r.contains(self.state.start)
    }

    pub(crate) fn tapped(&self, r: Rect) -> bool {
        self.state.released
            && self.state.gesture == Gesture::Pending
            && r.contains(self.state.start)
            && r.contains(self.state.position)
    }

    /// Lays `count` items out in as many columns as fit, each at least
    /// `min_width` dp wide. On a phone that is usually one; wider screens get
    /// more.
    pub fn grid(&mut self, min_width: f32, count: usize, mut item: impl FnMut(&mut Ui, usize)) {
        if count == 0 {
            return;
        }
        let fit = ((self.width + GAP) / (min_width + GAP)).floor() as usize;
        let columns = fit.clamp(1, count);
        let (x, width) = (self.x, self.width);
        let cell = (width - GAP * (columns - 1) as f32) / columns as f32;
        for row in 0..count.div_ceil(columns) {
            let top = self.y;
            let mut bottom = top;
            for column in 0..columns.min(count - row * columns) {
                self.x = x + column as f32 * (cell + GAP);
                self.width = cell;
                self.y = top;
                item(self, row * columns + column);
                bottom = bottom.max(self.y);
            }
            self.y = bottom;
        }
        self.x = x;
        self.width = width;
    }
}
