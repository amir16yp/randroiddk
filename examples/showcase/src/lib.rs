//! Every randroid-ui widget on one screen.

use randroid::{App, Event, Gestures, Key};
use randroid_ui::{Color, Motion, Transition, Ui};

randroid::main!(run);

fn run(app: &App) {
    // Kept between runs.
    let mut saved = app.store("settings");
    let mut taps = saved.get_or("taps", 0);
    let mut sound = saved.get_or("sound", true);
    let mut volume = saved.get_or("volume", 0.6);
    let mut hue = saved.get_or("hue", 235.0);
    let mut page = 0;
    let mut extras = Extras::default();
    extras.motion = saved.get_or("motion", extras.motion).min(MOTIONS.len() - 1);
    let mut gestures = Gestures::default();
    let (mut last_key, mut last_gesture) = (None, None);
    let started = std::time::Instant::now();
    randroid_ui::run(app, |ui| {
        // Writes only when something has changed.
        saved.set("taps", taps);
        saved.set("sound", sound);
        saved.set("volume", volume);
        saved.set("hue", hue);
        saved.set("motion", extras.motion);
        // The theme starts fresh each frame, so overrides go first.
        let lightness = if ui.is_dark() { 0.74 } else { 0.56 };
        ui.theme.accent = Color::hsl(hue, 0.9, lightness);
        ui.title("Showcase");
        ui.label("A native interface drawn with OpenGL ES. Rotate the phone and the cards reflow.");
        ui.set_motion(extras.motion());
        let before = page;
        ui.tabs(&mut page, &["Basics", "More", "Input"]);
        if before != page {
            // Only the input page takes back and runs the sensors.
            app.capture_back(page == 2);
            app.use_motion_sensors(page == 2);
        }
        let density = app.metrics().density;
        for gesture in gestures.update(ui.events(), started.elapsed().as_secs_f32(), density) {
            last_gesture = Some(gesture);
            randroid::log(&format!("gesture: {gesture:?}"));
        }
        for event in ui.events() {
            if let &Event::Key { key, down: true, .. } = event {
                last_key = Some(key);
                randroid::log(&format!("key: {key:?}"));
            }
        }
        if page == 2 {
            ui.card(|ui| {
                ui.heading("Touch");
                ui.label(&format!("Fingers down: {}", app.fingers().len()));
                ui.label(&last_gesture.map_or("Tap, swipe, hold or pinch".into(), |g| format!("{g:.0?}")));
            });
            ui.card(|ui| {
                ui.heading("Keys and gamepad");
                ui.label(&last_key.map_or("No key yet. Back is caught here.".into(), |k| format!("Last key: {k:?}")));
                let pad = app.gamepad();
                ui.label(&format!("Sticks {:.1?} {:.1?}", pad.left, pad.right));
                ui.label(&format!("Space held: {}", app.key_down(Key::Space)));
            });
            ui.card(|ui| {
                ui.heading("Motion sensors");
                let show = |v: Option<[f32; 3]>| v.map_or("none".into(), |v| format!("{v:.1?}"));
                ui.label(&format!("Acceleration {}", show(app.acceleration())));
                ui.label(&format!("Rotation {}", show(app.rotation_rate())));
            });
            return;
        }
        if page == 1 {
            ui.appear("more", Transition::SlideUp, |ui| extras.show(ui));
            return;
        }
        ui.grid(280.0, 3, |ui, card| {
            ui.card(|ui| match card {
                0 => {
                    ui.heading("Buttons");
                    ui.label(&format!("Tapped {taps} times"));
                    if ui.button("Tap me") {
                        taps += 1;
                        randroid::log(&format!("taps: {taps}"));
                    }
                    if ui.button_secondary("Reset") {
                        taps = 0;
                    }
                }
                1 => {
                    ui.heading("Settings");
                    let mut dark = ui.is_dark();
                    if ui.toggle("Dark theme", &mut dark) {
                        ui.set_dark(dark);
                        randroid::log(&format!("dark: {dark}"));
                    }
                    ui.toggle("Sound effects", &mut sound);
                    ui.label("Accent colour");
                    ui.slider(&mut hue, 0.0..=360.0);
                }
                _ => {
                    ui.heading("Volume");
                    ui.label(&format!("{:.0}%", volume * 100.0));
                    if ui.slider(&mut volume, 0.0..=1.0) {
                        randroid::log(&format!("volume: {volume:.2}"));
                    }
                    ui.progress(volume);
                }
            });
        });
    });
}

const MOTIONS: [Motion; 5] = [Motion::Off, Motion::Smooth, Motion::Snappy, Motion::Bouncy, Motion::Gentle];

struct Extras {
    motion: usize,
    plan: usize,
    agree: bool,
    count: i32,
    filters: [(&'static str, bool); 4],
    dialog: bool,
}

impl Default for Extras {
    fn default() -> Self {
        let filters = [("Rust", true), ("LLVM", false), ("Vulkan", false), ("עברית", false)];
        Self { motion: 1, plan: 0, agree: false, count: 2, filters, dialog: false }
    }
}

impl Extras {
    fn motion(&self) -> Motion {
        MOTIONS[self.motion]
    }

    fn show(&mut self, ui: &mut Ui) {
        ui.card(|ui| {
            ui.heading("Animation");
            ui.dropdown("Style", &mut self.motion, &["Off", "Smooth", "Snappy", "Bouncy", "Gentle"]);
            ui.expander("Loading states", |ui| {
                ui.spinner();
                ui.skeleton(3);
            });
        });
        ui.card(|ui| {
            ui.heading("Choices");
            ui.chips(&mut self.filters);
            ui.checkbox("I agree", &mut self.agree);
            ui.radio("Free", &mut self.plan, 0);
            ui.radio("Paid", &mut self.plan, 1);
            ui.divider();
            ui.stepper("Seats", &mut self.count, 1..=20);
            ui.badge("Inbox", 7);
        });
        if ui.button("Show dialog") {
            self.dialog = true;
        }
        let mut confirmed = false;
        ui.dialog("Save changes?", &mut self.dialog, |ui, open| {
            ui.label("This is a dialog. Tap outside to close it.");
            if ui.button("Save") {
                confirmed = true;
                *open = false;
            }
        });
        if confirmed {
            ui.toast("Saved 🎉");
            randroid::log("saved");
        }
    }
}
