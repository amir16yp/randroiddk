//! Every randroid-ui widget on one screen.

use randroid::App;
use randroid_ui::Color;

randroid::main!(run);

fn run(app: &App) {
    let mut taps = 0;
    let mut sound = true;
    let mut volume = 0.6;
    let mut hue = 235.0;
    randroid_ui::run(app, |ui| {
        // The theme starts fresh each frame, so overrides go first.
        let lightness = if ui.is_dark() { 0.74 } else { 0.56 };
        ui.theme.accent = Color::hsl(hue, 0.9, lightness);
        ui.title("Showcase");
        ui.label("A native interface drawn with OpenGL ES. Rotate the phone and the cards reflow.");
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
