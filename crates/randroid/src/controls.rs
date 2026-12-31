//! Keys, gamepads and touch gestures. Nothing here touches the platform.

use crate::{Event, Touch};

/// A key or button. Gamepad buttons start with `Pad`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// A letter (lower case) or digit.
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Enter,
    Space,
    Escape,
    Tab,
    Backspace,
    Shift,
    Ctrl,
    Alt,
    /// The system back button or gesture. See [`crate::App::capture_back`].
    Back,
    PadA,
    PadB,
    PadX,
    PadY,
    PadL1,
    PadR1,
    PadL2,
    PadR2,
    PadThumbLeft,
    PadThumbRight,
    PadStart,
    PadSelect,
}

impl Key {
    /// From an Android key code.
    pub fn from_code(code: i32) -> Option<Self> {
        Some(match code {
            7..=16 => Key::Char(char::from(b'0' + (code - 7) as u8)),
            29..=54 => Key::Char(char::from(b'a' + (code - 29) as u8)),
            19 => Key::Up,
            20 => Key::Down,
            21 => Key::Left,
            22 => Key::Right,
            23 | 66 => Key::Enter,
            62 => Key::Space,
            111 => Key::Escape,
            61 => Key::Tab,
            67 => Key::Backspace,
            59 | 60 => Key::Shift,
            113 | 114 => Key::Ctrl,
            57 | 58 => Key::Alt,
            4 => Key::Back,
            96 => Key::PadA,
            97 => Key::PadB,
            99 => Key::PadX,
            100 => Key::PadY,
            102 => Key::PadL1,
            103 => Key::PadR1,
            104 => Key::PadL2,
            105 => Key::PadR2,
            106 => Key::PadThumbLeft,
            107 => Key::PadThumbRight,
            108 => Key::PadStart,
            109 => Key::PadSelect,
            _ => return None,
        })
    }
}

/// Where a gamepad's sticks and triggers are. Right and down are positive.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gamepad {
    pub left: (f32, f32),
    pub right: (f32, f32),
    /// 0 to 1.
    pub left_trigger: f32,
    pub right_trigger: f32,
    /// The directional pad, each -1, 0 or 1.
    pub dpad: (f32, f32),
}

/// Ignores the wobble of a stick at rest, keeping the full range outside it.
pub fn dead_zone(x: f32, y: f32) -> (f32, f32) {
    const DEAD: f32 = 0.12;
    let length = x.hypot(y);
    if length <= DEAD {
        return (0.0, 0.0);
    }
    let scale = ((length - DEAD) / (1.0 - DEAD)).min(1.0) / length;
    (x * scale, y * scale)
}

/// A finger that is down now, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finger {
    pub id: i32,
    pub x: f32,
    pub y: f32,
    /// About 0 to 1; many screens report only a rough value.
    pub pressure: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    Tap { x: f32, y: f32 },
    /// Held still for half a second. Reported while still down.
    LongPress { x: f32, y: f32 },
    /// A quick flick, with how far it went in pixels.
    Swipe { dx: f32, dy: f32 },
    /// Two fingers moving apart (over 1) or together (under 1) since the last
    /// report, around a point.
    Pinch { scale: f32, x: f32, y: f32 },
}

struct Contact {
    id: i32,
    start: (f32, f32),
    at: (f32, f32),
    since: f32,
    moved: bool,
}

/// Turns touches into gestures. Keep one, and feed it every frame.
#[derive(Default)]
pub struct Gestures {
    contacts: Vec<Contact>,
    /// No tap, swipe or long press until every finger is up.
    spent: bool,
}

impl Gestures {
    fn spread(&self) -> Option<(f32, f32, f32)> {
        let [a, b, ..] = &self.contacts[..] else { return None };
        let distance = (a.at.0 - b.at.0).hypot(a.at.1 - b.at.1);
        Some((distance, (a.at.0 + b.at.0) / 2.0, (a.at.1 + b.at.1) / 2.0))
    }

    /// `seconds` counts from any fixed start; `density` is pixels per dp.
    pub fn update(&mut self, events: &[Event], seconds: f32, density: f32) -> Vec<Gesture> {
        let slop = 10.0 * density;
        let before = self.spread();
        let mut out = Vec::new();
        for event in events {
            let &Event::Touch { kind, id, x, y } = event else { continue };
            let index = self.contacts.iter().position(|c| c.id == id);
            if let Some(i) = index {
                let c = &mut self.contacts[i];
                c.at = (x, y);
                c.moved |= (x - c.start.0).hypot(y - c.start.1) > slop;
            }
            match (kind, index) {
                (Touch::Down, None) => {
                    self.contacts.push(Contact { id, start: (x, y), at: (x, y), since: seconds, moved: false });
                    self.spent |= self.contacts.len() > 1;
                }
                (Touch::Up | Touch::Cancel, Some(i)) => {
                    let c = self.contacts.remove(i);
                    if kind == Touch::Up && !self.spent {
                        let (dx, dy) = (c.at.0 - c.start.0, c.at.1 - c.start.1);
                        if !c.moved {
                            out.push(Gesture::Tap { x, y });
                        } else if seconds - c.since < 0.4 && dx.hypot(dy) > 50.0 * density {
                            out.push(Gesture::Swipe { dx, dy });
                        }
                    }
                    self.spent &= !self.contacts.is_empty();
                }
                _ => {}
            }
        }
        if let (Some((was, ..)), Some((now, x, y))) = (before, self.spread()) {
            if was > 1.0 && (now - was).abs() > 0.5 {
                out.push(Gesture::Pinch { scale: now / was, x, y });
            }
        }
        if let [c] = &self.contacts[..] {
            if !self.spent && !c.moved && seconds - c.since >= 0.5 {
                out.push(Gesture::LongPress { x: c.at.0, y: c.at.1 });
                self.spent = true;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(kind: Touch, id: i32, x: f32) -> Event {
        Event::Touch { kind, id, x, y: 0.0 }
    }

    #[test]
    fn tells_taps_swipes_and_long_presses_apart() {
        let mut g = Gestures::default();
        let tap = g.update(&[touch(Touch::Down, 0, 5.0), touch(Touch::Up, 0, 6.0)], 0.0, 1.0);
        assert_eq!(tap, [Gesture::Tap { x: 6.0, y: 0.0 }]);
        g.update(&[touch(Touch::Down, 0, 0.0)], 1.0, 1.0);
        assert_eq!(g.update(&[touch(Touch::Up, 0, 90.0)], 1.1, 1.0), [Gesture::Swipe { dx: 90.0, dy: 0.0 }]);
        g.update(&[touch(Touch::Down, 0, 0.0)], 2.0, 1.0);
        assert_eq!(g.update(&[], 2.6, 1.0), [Gesture::LongPress { x: 0.0, y: 0.0 }]);
        assert!(g.update(&[touch(Touch::Up, 0, 0.0)], 2.7, 1.0).is_empty(), "not also a tap");
    }

    #[test]
    fn two_fingers_pinch_and_do_not_tap() {
        let mut g = Gestures::default();
        g.update(&[touch(Touch::Down, 0, 0.0), touch(Touch::Down, 1, 100.0)], 0.0, 1.0);
        let pinch = g.update(&[touch(Touch::Move, 1, 200.0)], 0.1, 1.0);
        assert_eq!(pinch, [Gesture::Pinch { scale: 2.0, x: 100.0, y: 0.0 }]);
        assert!(g.update(&[touch(Touch::Up, 1, 200.0), touch(Touch::Up, 0, 0.0)], 0.2, 1.0).is_empty());
    }

    #[test]
    fn maps_codes_and_ignores_stick_wobble() {
        assert_eq!(Key::from_code(29), Some(Key::Char('a')));
        assert_eq!(Key::from_code(16), Some(Key::Char('9')));
        assert_eq!(Key::from_code(24), None, "volume stays with the system");
        assert_eq!(dead_zone(0.05, -0.05), (0.0, 0.0));
        assert_eq!(dead_zone(1.0, 0.0), (1.0, 0.0));
    }
}
