//! A small immediate-mode GUI. Describe the screen every frame; layout is in dp
//! and reflows with the window, and colours follow the system theme.
//!
//! ```ignore
//! randroid::main!(run);
//! fn run(app: &randroid::App) {
//!     let mut count = 0;
//!     randroid_ui::run(app, |ui| {
//!         ui.title("Counter");
//!         if ui.button(&format!("Pressed {count} times")) {
//!             count += 1;
//!         }
//!     });
//! }
//! ```

mod theme;
mod ui;
mod widgets;

#[cfg(target_os = "android")]
mod render;
#[cfg(target_os = "android")]
pub use render::run;

pub use theme::{Color, Theme};
pub use ui::{Draw, Input, TextMeasure, Ui, UiState};
