//! A small immediate-mode GUI. Describe the screen every frame; layout is in dp
//! and reflows with the window, and colours follow the system theme.
//!
//! Declare panels first ([`Ui::sidebar`], [`Ui::top_bar`], [`Ui::bottom_panel`]);
//! everything else fills the space they leave.
//!
//! ```ignore
//! randroid::main!(run);
//! fn run(app: &randroid::App) {
//!     let mut name = String::new();
//!     randroid_ui::run(app, |ui| {
//!         ui.top_bar("Hello");
//!         ui.text_field("name", &mut name, "Your name");
//!         ui.label(&format!("Hello, {name}"));
//!     });
//! }
//! ```

mod extra;
mod field;
mod image;
mod motion;
mod overlay;
mod panels;
mod theme;
mod ui;
mod widgets;

#[cfg(target_os = "android")]
mod render;
#[cfg(target_os = "android")]
pub use render::run;

#[cfg(test)]
mod tests;

pub use field::FieldResponse;
pub use image::Image;
pub use motion::{Motion, Transition};
pub use randroid::InputKind;
pub use theme::{Color, Theme};
pub use ui::{Draw, Input, InputRequest, Platform, Ui, UiState};
