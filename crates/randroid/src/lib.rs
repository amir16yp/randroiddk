//! Minimal runtime for native Android apps: lifecycle, touch input and a
//! software framebuffer, on top of the platform's `NativeActivity`.

#[cfg(target_os = "android")]
extern crate unwinding;

mod controls;
pub use controls::{dead_zone, Finger, Gamepad, Gesture, Gestures, Key};
mod frame;
pub use frame::{rgb, Frame};
mod input;
mod net;
pub use net::{BluetoothDevice, Network, NetworkKind, Pending, Request, Response};
pub use input::{byte_index, utf16_index, InputKind, TextInput};
mod overlay;
pub use overlay::{Control, Corner, Place, Shape, TouchControls};
mod permissions;
mod storage;
pub use storage::Store;
pub use permissions::{permission_names, PermissionState};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod connect;
#[cfg(target_os = "android")]
pub use connect::BluetoothSocket;
#[cfg(target_os = "android")]
mod device;
#[cfg(target_os = "android")]
mod files;
#[cfg(target_os = "android")]
mod jni;
#[cfg(target_os = "android")]
mod sys;
#[cfg(target_os = "android")]
pub mod text;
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
    /// The system language is written right to left.
    pub rtl: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Event {
    /// One finger, in window pixels. `id` stays stable while it is down.
    Touch { kind: Touch, id: i32, x: f32, y: f32 },
    /// A hardware keyboard or gamepad button, or back. The on-screen keyboard
    /// goes through [`TextInput`] instead.
    Key { key: Key, down: bool, repeat: bool },
    /// A mouse or trackpad pointer moving with no button held.
    Hover { x: f32, y: f32 },
    /// A wheel or two-finger trackpad scroll; positive `dy` is away from you.
    Scroll { x: f32, y: f32, dx: f32, dy: f32 },
}

/// The result of something that needs a permission.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Access<T> {
    Ready(T),
    /// The permission dialog is up; try again later.
    Asking,
    Denied,
    /// Allowed, but there is nothing to give.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy_metres: f32,
    /// How long ago the fix was taken.
    pub age_seconds: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    /// Plugged in and filling.
    pub charging: bool,
    /// The user asked apps to use less; drop frame rate and background work.
    pub saver: bool,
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
