//! On-screen sticks, buttons and d-pads for games. The logic knows nothing about
//! drawing: draw [`TouchControls::shapes`] with whatever renderer you have.

use crate::{Event, Frame, Insets, Touch};

/// The screen corner a control is placed from, so that it stays under the thumb
/// when the screen rotates or changes size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Where a control sits: the distance in dp from a corner (inside the system
/// bars) to its centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub corner: Corner,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

impl Place {
    pub fn new(corner: Corner, x: f32, y: f32, radius: f32) -> Self {
        Self { corner, x, y, radius }
    }
}

/// Names a control, as returned when it was added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control(pub usize);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Stick { floating: bool },
    DPad,
    Button,
}

struct Item {
    kind: Kind,
    place: Place,
    label: String,
    /// Where it is on screen, in pixels, as of the last update.
    centre: (f32, f32),
    radius: f32,
    /// Where a floating stick was put down.
    origin: Option<(f32, f32)>,
    /// The finger on it.
    finger: Option<i32>,
    value: (f32, f32),
    held: bool,
    pressed: bool,
    released: bool,
}

/// A circle to draw, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape<'a> {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    /// A knob or button face rather than the area around a stick.
    pub solid: bool,
    /// Being touched.
    pub active: bool,
    pub label: &'a str,
}

/// A set of controls. Keep one, add what the game needs, and call
/// [`TouchControls::update`] every frame.
#[derive(Default)]
pub struct TouchControls {
    items: Vec<Item>,
}

impl TouchControls {
    fn add(&mut self, kind: Kind, place: Place, label: &str) -> Control {
        self.items.push(Item {
            kind,
            place,
            label: label.to_owned(),
            centre: (0.0, 0.0),
            radius: 0.0,
            origin: None,
            finger: None,
            value: (0.0, 0.0),
            held: false,
            pressed: false,
            released: false,
        });
        Control(self.items.len() - 1)
    }

    /// An analogue stick that stays put.
    pub fn stick(&mut self, place: Place) -> Control {
        self.add(Kind::Stick { floating: false }, place, "")
    }

    /// A stick that appears wherever the thumb lands on its half of the screen,
    /// and rests at `place`.
    pub fn floating_stick(&mut self, place: Place) -> Control {
        self.add(Kind::Stick { floating: true }, place, "")
    }

    /// Eight directions.
    pub fn dpad(&mut self, place: Place) -> Control {
        self.add(Kind::DPad, place, "")
    }

    pub fn button(&mut self, place: Place, label: &str) -> Control {
        self.add(Kind::Button, place, label)
    }

    /// Takes this frame's input. `screen` is the window size in pixels.
    pub fn update(&mut self, events: &[Event], screen: (f32, f32), density: f32, insets: Insets) {
        for item in &mut self.items {
            let p = item.place;
            let x = match p.corner {
                Corner::TopLeft | Corner::BottomLeft => insets.left as f32 + p.x * density,
                _ => screen.0 - insets.right as f32 - p.x * density,
            };
            let y = match p.corner {
                Corner::TopLeft | Corner::TopRight => insets.top as f32 + p.y * density,
                _ => screen.1 - insets.bottom as f32 - p.y * density,
            };
            item.centre = (x, y);
            item.radius = p.radius * density;
            item.pressed = false;
            item.released = false;
        }
        for event in events {
            let &Event::Touch { kind, id, x, y } = event else { continue };
            match kind {
                Touch::Down => self.down(id, (x, y), screen.0),
                Touch::Move => self.moved(id, (x, y)),
                Touch::Up | Touch::Cancel => self.lift(id),
            }
        }
    }

    /// The closest button, stick or d-pad under a point.
    fn hit(&self, at: (f32, f32), buttons_only: bool) -> Option<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.finger.is_none() && (!buttons_only || i.kind == Kind::Button))
            // A little beyond the edge still counts: thumbs are imprecise.
            .map(|(n, i)| (n, (at.0 - i.centre.0).hypot(at.1 - i.centre.1) / i.radius.max(1.0)))
            .filter(|&(_, distance)| distance <= 1.25)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n)
    }

    fn down(&mut self, id: i32, at: (f32, f32), width: f32) {
        // A finger that was never seen lifting is gone now.
        self.lift(id);
        let found = self.hit(at, false).or_else(|| {
            self.items.iter().position(|i| {
                matches!(i.kind, Kind::Stick { floating: true })
                    && i.finger.is_none()
                    && (at.0 < width / 2.0) == (i.centre.0 < width / 2.0)
            })
        });
        let Some(n) = found else { return };
        let item = &mut self.items[n];
        item.finger = Some(id);
        if item.kind == (Kind::Stick { floating: true }) {
            item.origin = Some(at);
        }
        item.pressed = !item.held;
        item.held = true;
        item.push(at);
    }

    fn moved(&mut self, id: i32, at: (f32, f32)) {
        let Some(n) = self.items.iter().position(|i| i.finger == Some(id)) else { return };
        // A thumb may roll from one button to the next.
        if self.items[n].kind == Kind::Button {
            if let Some(next) = self.hit(at, true) {
                let away = (at.0 - self.items[n].centre.0).hypot(at.1 - self.items[n].centre.1);
                if away > self.items[n].radius {
                    self.lift(id);
                    let item = &mut self.items[next];
                    (item.finger, item.pressed, item.held) = (Some(id), true, true);
                }
            }
            return;
        }
        self.items[n].push(at);
    }

    fn lift(&mut self, id: i32) {
        for item in self.items.iter_mut().filter(|i| i.finger == Some(id)) {
            item.finger = None;
            item.origin = None;
            item.value = (0.0, 0.0);
            item.held = false;
            item.released = true;
        }
    }

    /// Where a stick or d-pad points; right and down are positive, and the
    /// length is at most 1. A d-pad gives -1, 0 or 1 on each axis.
    pub fn value(&self, control: Control) -> (f32, f32) {
        self.items.get(control.0).map_or((0.0, 0.0), |i| i.value)
    }

    /// A finger is on it.
    pub fn held(&self, control: Control) -> bool {
        self.items.get(control.0).is_some_and(|i| i.held)
    }

    /// It was touched during the last update, even if already let go.
    pub fn pressed(&self, control: Control) -> bool {
        self.items.get(control.0).is_some_and(|i| i.pressed)
    }

    /// It was let go during the last update.
    pub fn released(&self, control: Control) -> bool {
        self.items.get(control.0).is_some_and(|i| i.released)
    }

    /// Lets go of everything, for when the controls are hidden or paused.
    pub fn reset(&mut self) {
        for item in &mut self.items {
            (item.finger, item.origin, item.value) = (None, None, (0.0, 0.0));
            (item.held, item.pressed, item.released) = (false, false, false);
        }
    }

    /// What to draw, back to front.
    pub fn shapes(&self) -> Vec<Shape<'_>> {
        let mut out = Vec::new();
        for item in &self.items {
            let (x, y) = item.origin.unwrap_or(item.centre);
            let (radius, active, label) = (item.radius, item.held, item.label.as_str());
            let solid = item.kind == Kind::Button;
            out.push(Shape { x, y, radius, solid, active, label });
            let knob = |dx: f32, dy: f32, size: f32, label| Shape {
                x: x + dx * radius,
                y: y + dy * radius,
                radius: radius * size,
                solid: true,
                active,
                label,
            };
            match item.kind {
                Kind::Stick { .. } => out.push(knob(item.value.0, item.value.1, 0.45, "")),
                Kind::DPad => {
                    for (dx, dy, arrow) in [(-1.0, 0.0, "◀"), (1.0, 0.0, "▶"), (0.0, -1.0, "▲"), (0.0, 1.0, "▼")] {
                        let lit = (dx != 0.0 && item.value.0 == dx) || (dy != 0.0 && item.value.1 == dy);
                        out.push(Shape { active: lit, ..knob(dx * 0.62, dy * 0.62, 0.3, arrow) });
                    }
                }
                Kind::Button => {}
            }
        }
        out
    }

    /// Draws into a software frame, without labels. `color` is from [`crate::rgb`].
    pub fn paint(&self, frame: &mut Frame, color: u32) {
        for shape in self.shapes() {
            let r = shape.radius;
            // Solid shapes are discs; areas are rings, so the game shows through.
            let inner = if shape.solid || shape.active { 0.0 } else { r * 0.9 };
            for row in -(r as i32)..=r as i32 {
                let dy = row as f32;
                let outer = (r * r - dy * dy).max(0.0).sqrt();
                let hole = (inner * inner - dy * dy).max(0.0).sqrt();
                let (x, y) = (shape.x as i32, shape.y as i32 + row);
                if hole > 0.0 {
                    let width = (outer - hole) as i32;
                    frame.fill_rect(x - outer as i32, y, width, 1, color);
                    frame.fill_rect(x + hole as i32, y, width, 1, color);
                } else {
                    frame.fill_rect(x - outer as i32, y, 2 * outer as i32, 1, color);
                }
            }
        }
    }
}

impl Item {
    fn push(&mut self, at: (f32, f32)) {
        let (cx, cy) = self.origin.unwrap_or(self.centre);
        let (x, y) = ((at.0 - cx) / self.radius.max(1.0), (at.1 - cy) / self.radius.max(1.0));
        let length = x.hypot(y);
        self.value = match self.kind {
            Kind::Stick { .. } => {
                let scale = 1.0 / length.max(1.0);
                crate::dead_zone(x * scale, y * scale)
            }
            Kind::DPad if length > 0.25 => {
                // An axis counts within 67.5 degrees of it, giving diagonals.
                let step = |v: f32| if v.abs() > length * 0.383 { v.signum() } else { 0.0 };
                (step(x), step(y))
            }
            _ => (0.0, 0.0),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(kind: Touch, id: i32, x: f32, y: f32) -> Event {
        Event::Touch { kind, id, x, y }
    }

    fn feed(controls: &mut TouchControls, events: &[Event]) {
        controls.update(events, (1000.0, 500.0), 1.0, Insets::default());
    }

    #[test]
    fn stick_and_button_work_at_once() {
        let mut c = TouchControls::default();
        let stick = c.stick(Place::new(Corner::BottomLeft, 100.0, 100.0, 50.0));
        let jump = c.button(Place::new(Corner::BottomRight, 100.0, 100.0, 40.0), "A");
        feed(&mut c, &[touch(Touch::Down, 0, 100.0, 400.0), touch(Touch::Down, 1, 900.0, 400.0)]);
        assert!(c.pressed(jump) && c.held(jump) && c.held(stick));
        feed(&mut c, &[touch(Touch::Move, 0, 400.0, 400.0)]);
        assert_eq!(c.value(stick), (1.0, 0.0), "clamped to full right");
        assert!(!c.pressed(jump), "only for one frame");
        feed(&mut c, &[touch(Touch::Up, 1, 900.0, 400.0)]);
        assert!(c.released(jump) && !c.held(jump) && c.held(stick));
    }

    #[test]
    fn a_quick_tap_is_not_lost() {
        let mut c = TouchControls::default();
        let b = c.button(Place::new(Corner::TopLeft, 50.0, 50.0, 40.0), "B");
        feed(&mut c, &[touch(Touch::Down, 0, 50.0, 50.0), touch(Touch::Up, 0, 50.0, 50.0)]);
        assert!(c.pressed(b) && c.released(b) && !c.held(b));
    }

    #[test]
    fn floating_stick_dpad_and_rolling_between_buttons() {
        let mut c = TouchControls::default();
        let stick = c.floating_stick(Place::new(Corner::BottomLeft, 100.0, 100.0, 50.0));
        let pad = c.dpad(Place::new(Corner::TopRight, 100.0, 100.0, 60.0));
        let a = c.button(Place::new(Corner::BottomRight, 60.0, 60.0, 30.0), "A");
        let b = c.button(Place::new(Corner::BottomRight, 130.0, 60.0, 30.0), "B");
        feed(&mut c, &[touch(Touch::Down, 0, 300.0, 200.0), touch(Touch::Move, 0, 300.0, 250.0)]);
        assert_eq!(c.value(stick), (0.0, 1.0), "measured from where it landed");
        feed(&mut c, &[touch(Touch::Down, 1, 940.0, 60.0)]);
        assert_eq!(c.value(pad), (1.0, -1.0));
        feed(&mut c, &[touch(Touch::Down, 2, 940.0, 440.0)]);
        feed(&mut c, &[touch(Touch::Move, 2, 870.0, 440.0)]);
        assert!(c.released(a) && c.pressed(b) && !c.held(a));
        c.reset();
        assert!(!c.held(stick) && c.value(pad) == (0.0, 0.0));
    }
}
