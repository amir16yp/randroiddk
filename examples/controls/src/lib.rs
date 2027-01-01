//! On-screen game controls: a floating stick moves the dot, a d-pad nudges it,
//! A makes it jump in size and B recentres it.

use randroid::{App, Corner, Place, TouchControls};
use randroid_ui::{Motion, Ui};

randroid::main!(run);

fn run(app: &App) {
    let mut controls = TouchControls::default();
    let stick = controls.floating_stick(Place::new(Corner::BottomLeft, 100.0, 110.0, 60.0));
    let dpad = controls.dpad(Place::new(Corner::BottomLeft, 100.0, 270.0, 56.0));
    let a = controls.button(Place::new(Corner::BottomRight, 66.0, 150.0, 36.0), "A");
    let b = controls.button(Place::new(Corner::BottomRight, 140.0, 86.0, 36.0), "B");
    let mut dot = (0.5f32, 0.35f32);
    let mut presses = (0, 0);
    randroid_ui::run(app, |ui: &mut Ui| {
        ui.set_motion(Motion::Bouncy);
        ui.title("Touch controls");
        ui.touch_controls(&mut controls);
        let ((sx, sy), (dx, dy)) = (controls.value(stick), controls.value(dpad));
        dot.0 = (dot.0 + sx * 0.012 + dx * 0.004).clamp(0.0, 1.0);
        dot.1 = (dot.1 + sy * 0.006 + dy * 0.002).clamp(0.0, 1.0);
        presses.0 += u32::from(controls.pressed(a));
        presses.1 += u32::from(controls.pressed(b));
        if controls.pressed(b) {
            dot = (0.5, 0.35);
        }
        for (name, control) in [("A", a), ("B", b)] {
            if controls.pressed(control) {
                randroid::log(&format!("pressed {name}"));
            }
        }
        ui.card(|ui| {
            ui.label(&format!("Stick {sx:.2}, {sy:.2}"));
            ui.label(&format!("D-pad {dx:.0}, {dy:.0}"));
            ui.label(if controls.held(a) { "A held" } else { "A up" });
            ui.label(if controls.held(b) { "B held (recentres)" } else { "B up" });
            let size = ui.animate("size", if controls.held(a) { 1.0 } else { 0.0 });
            ui.label(&format!("Presses: A {}, B {}", presses.0, presses.1));
            ui.progress(dot.0);
            ui.progress(dot.1);
            ui.progress(size);
        });
    });
}
