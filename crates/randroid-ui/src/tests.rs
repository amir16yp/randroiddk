use crate::ui::Rect;
use crate::{Image, Input, InputRequest, Platform, Ui, UiState};
use randroid::{Event, Insets, TextInput, Touch};

/// Every character is half as wide as it is tall.
struct Mono;

impl Platform for Mono {
    fn text_size(&self, text: &str, size: f32, width: Option<f32>) -> (f32, f32) {
        let natural = text.chars().count() as f32 * size * 0.5;
        match width {
            Some(width) => (width, size * (natural / width).ceil().max(1.0)),
            None => (natural, size),
        }
    }
    fn caret_x(&self, text: &str, size: f32, index: usize) -> f32 {
        self.text_size(&text[..index], size, None).0
    }
    fn index_at(&self, text: &str, _: f32, _: f32) -> usize {
        text.len()
    }
    fn image_size(&self, _: &Image) -> (f32, f32) {
        (100.0, 50.0)
    }
}

fn input(width: f32) -> Input {
    Input { width, height: 800.0, density: 1.0, insets: Insets::default(), dark: false, rtl: false, time: 0.0 }
}

fn touch(kind: Touch, x: f32, y: f32) -> Event {
    Event::Touch { kind, id: 0, x, y }
}

fn tap(x: f32, y: f32) -> [Event; 2] {
    [touch(Touch::Down, x, y), touch(Touch::Up, x, y)]
}

/// Runs one frame with a single button at the top; true if it was clicked.
fn button_frame(state: &mut UiState, events: &[Event]) -> bool {
    let mut ui = Ui::new(state, &Mono, input(400.0), events);
    let clicked = ui.button("ok");
    ui.finish();
    clicked
}

#[test]
fn grid_adds_columns_on_wide_screens() {
    for (screen, expected) in [(400.0, 1), (900.0, 3)] {
        let mut state = UiState::default();
        let mut ui = Ui::new(&mut state, &Mono, input(screen), &[]);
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
    assert!(button_frame(&mut state, &tap(50.0, 40.0)));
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
    let mut ui = Ui::new(&mut state, &Mono, input(400.0), &events);
    let mut value = 0.0;
    assert!(ui.slider(&mut value, 0.0..=10.0));
    assert_eq!(value, 10.0);
}

fn field_frame(state: &mut UiState, value: &mut String, events: &[Event]) -> crate::FieldResponse {
    let mut ui = Ui::new(state, &Mono, input(400.0), events);
    let response = ui.text_field("name", value, "Name");
    ui.finish();
    response
}

#[test]
fn text_field_follows_the_keyboard_and_the_app() {
    let mut state = UiState::default();
    let mut value = String::new();
    field_frame(&mut state, &mut value, &tap(100.0, 40.0));
    assert!(matches!(state.requests[..], [InputRequest::Start { .. }]));
    state.requests.clear();

    state.keyboard = Some(TextInput { text: "שלום".into(), cursor: 8, submitted: true });
    let response = field_frame(&mut state, &mut value, &[]);
    assert_eq!(value, "שלום");
    assert!(response.changed && response.submitted);

    value.clear();
    field_frame(&mut state, &mut value, &[]);
    assert_eq!(state.requests, [InputRequest::SetText(String::new())]);
    state.requests.clear();

    // A tap on empty space lets go.
    field_frame(&mut state, &mut value, &tap(100.0, 500.0));
    assert_eq!(state.requests, [InputRequest::Stop]);
    assert!(!state.editing());
}

fn chat_frame(state: &mut UiState, width: f32, events: &[Event]) -> (bool, Rect) {
    let mut ui = Ui::new(state, &Mono, input(width), events);
    let mut picked = false;
    ui.sidebar("channels", 240.0, |ui| picked = ui.list_item("general", false));
    ui.top_bar("chat");
    let area = ui.area;
    ui.label("hello");
    ui.finish();
    (picked, area)
}

#[test]
fn sidebar_docks_when_wide_and_hides_in_a_drawer_when_narrow() {
    let mut state = UiState::default();
    chat_frame(&mut state, 900.0, &[]);
    let (picked, area) = chat_frame(&mut state, 900.0, &tap(50.0, 30.0));
    assert!(picked);
    assert_eq!((area.x, area.w), (240.0, 660.0));

    let mut state = UiState::default();
    chat_frame(&mut state, 400.0, &[]);
    let (_, area) = chat_frame(&mut state, 400.0, &tap(28.0, 28.0)); // menu button
    assert_eq!(area.w, 400.0);
    assert!(state.drawer_open);
    let (picked, _) = chat_frame(&mut state, 400.0, &tap(50.0, 30.0));
    assert!(picked);
    chat_frame(&mut state, 400.0, &tap(390.0, 400.0));
    assert!(!state.drawer_open);
}

/// Runs `frames` at 60 per second, returning the animated value of each.
fn follow(motion: crate::Motion, frames: usize) -> Vec<f32> {
    let mut state = UiState::default();
    (0..frames)
        .map(|frame| {
            let time = frame as f32 / 60.0;
            let mut ui = Ui::new(&mut state, &Mono, Input { time, ..input(400.0) }, &[]);
            ui.set_motion(motion);
            let value = ui.animate("x", if frame == 0 { 0.0 } else { 1.0 });
            ui.finish();
            value
        })
        .collect()
}

#[test]
fn motion_styles_settle_differently() {
    use crate::Motion::*;
    assert_eq!(follow(Off, 2), [0.0, 1.0]);
    for motion in [Smooth, Snappy, Bouncy, Gentle] {
        let values = follow(motion, 120);
        assert!(values[1] > 0.0 && values[1] < 0.5, "{motion:?} starts gently");
        assert!((values[119] - 1.0).abs() < 0.01, "{motion:?} arrives");
        let peak = values.iter().fold(0.0, |a: f32, &b| a.max(b));
        assert_eq!(peak > 1.05, motion == Bouncy, "{motion:?} peak {peak}");
    }
}

fn dialog_frame(state: &mut UiState, open: &mut bool, events: &[Event]) -> bool {
    let mut ui = Ui::new(state, &Mono, input(400.0), events);
    let behind = ui.button("behind");
    ui.dialog("Sure?", open, |ui, _| {
        ui.button("yes");
    });
    ui.finish();
    behind
}

#[test]
fn a_dialog_blocks_what_is_behind_and_closes_from_outside() {
    let (mut state, mut open) = (UiState::default(), true);
    dialog_frame(&mut state, &mut open, &[]);
    assert!(!dialog_frame(&mut state, &mut open, &tap(50.0, 40.0)));
    assert!(!open);
    dialog_frame(&mut state, &mut open, &[]);
    assert!(dialog_frame(&mut state, &mut open, &tap(50.0, 40.0)));
}

#[test]
fn dropdown_opens_and_picks() {
    let mut state = UiState::default();
    let mut choice = 0;
    let mut frame = |events: &[Event], choice: &mut usize| {
        let mut ui = Ui::new(&mut state, &Mono, input(400.0), events);
        let changed = ui.dropdown("Size", choice, &["S", "M"]);
        ui.finish();
        changed
    };
    frame(&tap(100.0, 40.0), &mut choice);
    // The second option is below the 48dp header, a gap and the first row.
    assert!(frame(&tap(100.0, 20.0 + 48.0 + 12.0 + 44.0 + 12.0 + 20.0), &mut choice));
    assert_eq!(choice, 1);
}

#[test]
fn drawer_follows_the_finger_when_motion_is_on() {
    let mut state = UiState::default();
    let mut frame = |events: &[Event]| {
        let mut ui = Ui::new(&mut state, &Mono, input(400.0), events);
        ui.set_motion(crate::Motion::Smooth);
        ui.sidebar("s", 200.0, |ui| ui.heading("menu"));
        ui.label("content");
        ui.finish().into_iter().find_map(|d| match d {
            crate::Draw::Text { x, text, .. } if text == "menu" => Some(x),
            _ => None,
        })
    };
    frame(&[]);
    assert_eq!(frame(&[]), None);
    let half = frame(&[touch(Touch::Down, 100.0, 400.0), touch(Touch::Move, 200.0, 400.0)]);
    let more = frame(&[touch(Touch::Move, 250.0, 400.0)]);
    assert!(half.unwrap() < more.unwrap() && more.unwrap() < 10.0, "{half:?} {more:?}");
}
