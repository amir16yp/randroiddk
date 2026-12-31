//! Minimal runtime for native Android apps: lifecycle, touch input and a
//! software framebuffer, on top of the platform's `NativeActivity`.

#[cfg(target_os = "android")]
extern crate unwinding;

mod frame;
pub use frame::{rgb, Frame};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod jni;
#[cfg(target_os = "android")]
mod sys;
#[cfg(target_os = "android")]
pub use android::{log, on_create, App, Attachment, NativeWindow};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Touch {
    Down,
    Move,
    Up,
    /// The system took the gesture over; do not treat it as a tap.
    Cancel,
}

/// Space covered by system bars and cutouts, in pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Insets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    /// Pixels per density-independent pixel (dp).
    pub density: f32,
    pub insets: Insets,
    /// The system is set to dark mode.
    pub dark: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Event {
    /// One finger, in window pixels. `id` stays stable while it is down.
    Touch { kind: Touch, id: i32, x: f32, y: f32 },
}

/// Declares the app's entry point. The function runs on its own thread and
/// should return once [`App::running`] is false.
///
/// Expands to nothing on non-Android targets, so game logic can be unit tested
/// on the host.
#[macro_export]
macro_rules! main {
    ($entry:path) => {
        #[cfg(target_os = "android")]
        #[no_mangle]
        pub unsafe extern "C" fn ANativeActivity_onCreate(
            activity: *mut ::core::ffi::c_void,
            _saved_state: *mut ::core::ffi::c_void,
            _saved_state_size: usize,
        ) {
            $crate::on_create(activity, $entry)
        }
    };
}
