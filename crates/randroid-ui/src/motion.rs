//! Optional animation: values that spring towards their target, and
//! transitions for things that appear.

use crate::ui::MARGIN;
use crate::{Draw, Ui};

/// How things move. The default is [`Motion::Off`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Off,
    Smooth,
    Snappy,
    /// Overshoots a little.
    Bouncy,
    /// Slow and soft.
    Gentle,
}

impl Motion {
    /// Spring stiffness and damping.
    fn spring(self) -> Option<(f32, f32)> {
        match self {
            Motion::Off => None,
            Motion::Smooth => Some((170.0, 26.0)),
            Motion::Snappy => Some((600.0, 49.0)),
            Motion::Bouncy => Some((260.0, 14.0)),
            Motion::Gentle => Some((60.0, 16.0)),
        }
    }
}

/// How something arrives. See [`Ui::appear`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Fade,
    SlideUp,
    SlideDown,
    /// From the leading edge.
    SlideSide,
}

#[derive(Clone, Copy)]
pub(crate) struct Spring {
    value: f32,
    velocity: f32,
    pub(crate) seen: u64,
}

/// Moves and fades finished drawing.
pub(crate) fn transform(draws: &mut [Draw], dx: f32, dy: f32, opacity: f32) {
    for draw in draws {
        match draw {
            Draw::Rect { x, y, color, .. } | Draw::Text { x, y, color, .. } => {
                (*x, *y) = (*x + dx, *y + dy);
                color.0[3] *= opacity;
            }
            Draw::Image { x, y, alpha, .. } => {
                (*x, *y) = (*x + dx, *y + dy);
                *alpha *= opacity;
            }
            Draw::Clip { x, y, .. } => (*x, *y) = (*x + dx, *y + dy),
            Draw::Unclip => {}
        }
    }
}

impl Ui<'_> {
    pub fn motion(&self) -> Motion {
        self.state.motion
    }

    /// Turns animation on or off for the whole interface.
    pub fn set_motion(&mut self, motion: Motion) {
        self.state.motion = motion;
    }

    /// A value that follows `target` in the current [`Motion`], for animating
    /// anything of your own. `id` tells values apart.
    pub fn animate(&mut self, id: &str, target: f32) -> f32 {
        self.spring(id, target, target)
    }

    /// As [`Ui::animate`], but starting at `from` when first seen.
    pub(crate) fn spring(&mut self, id: &str, from: f32, target: f32) -> f32 {
        let (frame, dt) = (self.state.frame, self.dt);
        let Some((stiffness, damping)) = self.state.motion.spring() else {
            self.state.springs.remove(id);
            return target;
        };
        let s = self.state.springs.entry(id.to_owned()).or_insert(Spring { value: from, velocity: 0.0, seen: 0 });
        if s.seen != frame {
            s.seen = frame;
            // Small steps keep stiff springs stable.
            let steps = (dt / 0.004).ceil().max(1.0);
            let step = dt / steps;
            for _ in 0..steps as usize {
                s.velocity += (stiffness * (target - s.value) - damping * s.velocity) * step;
                s.value += s.velocity * step;
            }
            if (target - s.value).abs() < 0.001 && s.velocity.abs() < 0.01 {
                (s.value, s.velocity) = (target, 0.0);
            }
        }
        s.value
    }

    /// Puts an animated value where the finger has it, to carry on from there.
    pub(crate) fn hold(&mut self, id: &str, value: f32) {
        if self.state.motion != Motion::Off {
            let seen = self.state.frame;
            self.state.springs.insert(id.to_owned(), Spring { value, velocity: 0.0, seen });
        }
    }

    /// A name for this widget's animation that survives scrolling. Widgets
    /// with the same label are told apart by their order.
    pub(crate) fn key(&mut self, kind: &str, label: &str) -> String {
        let n = self.repeats.entry(format!("{kind}/{label}")).or_insert(0);
        *n += 1;
        format!("{kind}/{label}/{n}")
    }

    /// Animates whatever `content` adds as it first shows up, and again if it
    /// is left out for a frame and returns.
    pub fn appear(&mut self, id: &str, transition: Transition, content: impl FnOnce(&mut Ui)) {
        self.ensure_content();
        let at = self.draws.len();
        content(self);
        let t = self.spring(&format!("appear/{id}"), 0.0, 1.0);
        let away = (1.0 - t) * MARGIN * 2.0;
        let (dx, dy) = match transition {
            Transition::Fade => (0.0, 0.0),
            Transition::SlideUp => (0.0, away),
            Transition::SlideDown => (0.0, -away),
            Transition::SlideSide => (if self.rtl { away } else { -away }, 0.0),
        };
        if t != 1.0 {
            transform(&mut self.draws[at..], dx, dy, t.clamp(0.0, 1.0));
        }
    }
}
