//! OpenGL ES 3.0 on a randroid window. The GL API itself is [`glow`].
#![cfg(target_os = "android")]

mod egl;

pub use glow;

use randroid::App;
use std::{ffi::CString, ptr, thread, time::Duration};

/// An EGL context. Create it, and use it, on the app thread.
pub struct Gles {
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
    /// Loaded on the first frame, since that needs a current context.
    gl: Option<glow::Context>,
}

/// The window surface, stored with the window so both die together.
struct Surface {
    display: usize,
    surface: usize,
    context: usize,
}

impl Drop for Surface {
    fn drop(&mut self) {
        // EGL defers this if the surface is still current on the app thread.
        unsafe { egl::eglDestroySurface(self.display as egl::Display, self.surface as egl::Surface) };
    }
}

fn error(what: &str) -> String {
    format!("{what} failed (EGL error {:#x})", unsafe { egl::eglGetError() })
}

impl Gles {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let display = egl::eglGetDisplay(ptr::null_mut());
            if egl::eglInitialize(display, ptr::null_mut(), ptr::null_mut()) == 0 {
                return Err(error("eglInitialize"));
            }
            let attributes = [
                egl::SURFACE_TYPE, egl::WINDOW_BIT,
                egl::RENDERABLE_TYPE, egl::OPENGL_ES3_BIT,
                egl::RED_SIZE, 8, egl::GREEN_SIZE, 8, egl::BLUE_SIZE, 8,
                egl::DEPTH_SIZE, 16,
                egl::NONE,
            ];
            let mut config = ptr::null_mut();
            let mut count = 0;
            if egl::eglChooseConfig(display, attributes.as_ptr(), &mut config, 1, &mut count) == 0 || count == 0 {
                return Err(error("eglChooseConfig"));
            }
            let version = [egl::CONTEXT_CLIENT_VERSION, 3, egl::NONE];
            let context = egl::eglCreateContext(display, config, ptr::null_mut(), version.as_ptr());
            if context.is_null() {
                return Err(error("eglCreateContext"));
            }
            Ok(Self { display, config, context, gl: None })
        }
    }

    /// Runs `paint(gl, width, height)` with the context current, then presents.
    /// Returns false, after a short sleep, while nothing is visible.
    ///
    /// Create GL objects from inside `paint`: the context is only current there.
    pub fn frame(&mut self, app: &App, paint: impl FnOnce(&glow::Context, i32, i32)) -> bool {
        let presented = app.with_window(|window, attachment| unsafe {
            let ours = attachment
                .as_ref()
                .and_then(|a| a.downcast_ref::<Surface>())
                .filter(|s| s.context == self.context as usize)
                .map(|s| s.surface as egl::Surface);
            let surface = match ours {
                Some(surface) => surface,
                None => {
                    *attachment = None;
                    egl::eglMakeCurrent(self.display, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
                    let surface = egl::eglCreateWindowSurface(self.display, self.config, window.as_ptr(), ptr::null());
                    if surface.is_null() {
                        randroid::log(&error("eglCreateWindowSurface"));
                        return false;
                    }
                    *attachment = Some(Box::new(Surface {
                        display: self.display as usize,
                        surface: surface as usize,
                        context: self.context as usize,
                    }));
                    surface
                }
            };
            if egl::eglMakeCurrent(self.display, surface, surface, self.context) == 0 {
                randroid::log(&error("eglMakeCurrent"));
                *attachment = None;
                return false;
            }
            let (mut width, mut height) = (0, 0);
            egl::eglQuerySurface(self.display, surface, egl::WIDTH, &mut width);
            egl::eglQuerySurface(self.display, surface, egl::HEIGHT, &mut height);
            let gl = self.gl.get_or_insert_with(|| {
                glow::Context::from_loader_function(|name| {
                    let name = CString::new(name).unwrap_or_default();
                    egl::eglGetProcAddress(name.as_ptr())
                })
            });
            paint(gl, width, height);
            if egl::eglSwapBuffers(self.display, surface) == 0 {
                randroid::log(&error("eglSwapBuffers"));
                *attachment = None;
                return false;
            }
            true
        });
        if presented != Some(true) {
            thread::sleep(Duration::from_millis(16));
        }
        presented == Some(true)
    }
}

impl Drop for Gles {
    fn drop(&mut self) {
        unsafe {
            egl::eglMakeCurrent(self.display, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            egl::eglDestroyContext(self.display, self.context);
        }
    }
}
