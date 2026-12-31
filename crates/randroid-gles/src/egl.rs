use std::ffi::{c_char, c_void};

pub type Display = *mut c_void;
pub type Config = *mut c_void;
pub type Context = *mut c_void;
pub type Surface = *mut c_void;

pub const NONE: i32 = 0x3038;
pub const RED_SIZE: i32 = 0x3024;
pub const GREEN_SIZE: i32 = 0x3023;
pub const BLUE_SIZE: i32 = 0x3022;
pub const DEPTH_SIZE: i32 = 0x3025;
pub const SURFACE_TYPE: i32 = 0x3033;
pub const WINDOW_BIT: i32 = 0x0004;
pub const RENDERABLE_TYPE: i32 = 0x3040;
pub const OPENGL_ES3_BIT: i32 = 0x0040;
pub const CONTEXT_CLIENT_VERSION: i32 = 0x3098;
pub const HEIGHT: i32 = 0x3056;
pub const WIDTH: i32 = 0x3057;

#[link(name = "EGL")]
extern "C" {
    pub fn eglGetDisplay(native: *mut c_void) -> Display;
    pub fn eglInitialize(display: Display, major: *mut i32, minor: *mut i32) -> u32;
    pub fn eglChooseConfig(display: Display, attributes: *const i32, configs: *mut Config, size: i32, count: *mut i32) -> u32;
    pub fn eglCreateContext(display: Display, config: Config, share: Context, attributes: *const i32) -> Context;
    pub fn eglDestroyContext(display: Display, context: Context) -> u32;
    pub fn eglCreateWindowSurface(display: Display, config: Config, window: *mut c_void, attributes: *const i32) -> Surface;
    pub fn eglDestroySurface(display: Display, surface: Surface) -> u32;
    pub fn eglMakeCurrent(display: Display, draw: Surface, read: Surface, context: Context) -> u32;
    pub fn eglQuerySurface(display: Display, surface: Surface, attribute: i32, value: *mut i32) -> u32;
    pub fn eglSwapBuffers(display: Display, surface: Surface) -> u32;
    pub fn eglGetProcAddress(name: *const c_char) -> *const c_void;
    pub fn eglGetError() -> i32;
}
