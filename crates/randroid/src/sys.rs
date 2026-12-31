//! Hand-written bindings to the parts of the platform ABI we use.
#![allow(non_snake_case)]

use std::ffi::{c_char, c_int, c_void};

macro_rules! opaque {
    ($($name:ident),*) => {$( #[repr(C)] pub struct $name { _private: [u8; 0] } )*};
}
opaque!(ANativeWindow, AInputQueue, AInputEvent, ALooper, AConfiguration, AAssetManager);
opaque!(ASensorManager, ASensorEventQueue, ASensor);

#[repr(C)]
pub struct ASensorEvent {
    pub version: i32,
    pub sensor: i32,
    pub kind: i32,
    pub reserved: i32,
    pub timestamp: i64,
    pub data: [f32; 16],
    pub flags: u32,
    pub reserved1: [i32; 3],
}

pub type ActivityFn = Option<unsafe extern "C" fn(*mut ANativeActivity)>;
pub type WindowFn = Option<unsafe extern "C" fn(*mut ANativeActivity, *mut ANativeWindow)>;
pub type QueueFn = Option<unsafe extern "C" fn(*mut ANativeActivity, *mut AInputQueue)>;

#[repr(C)]
pub struct Callbacks {
    pub onStart: ActivityFn,
    pub onResume: ActivityFn,
    pub onSaveInstanceState: *const c_void,
    pub onPause: ActivityFn,
    pub onStop: ActivityFn,
    pub onDestroy: ActivityFn,
    pub onWindowFocusChanged: Option<unsafe extern "C" fn(*mut ANativeActivity, c_int)>,
    pub onNativeWindowCreated: WindowFn,
    pub onNativeWindowResized: WindowFn,
    pub onNativeWindowRedrawNeeded: WindowFn,
    pub onNativeWindowDestroyed: WindowFn,
    pub onInputQueueCreated: QueueFn,
    pub onInputQueueDestroyed: QueueFn,
    pub onContentRectChanged: Option<unsafe extern "C" fn(*mut ANativeActivity, *const c_void)>,
    pub onConfigurationChanged: ActivityFn,
    pub onLowMemory: ActivityFn,
}

#[repr(C)]
pub struct ANativeActivity {
    pub callbacks: *mut Callbacks,
    pub vm: *mut c_void,
    pub env: *mut c_void,
    pub clazz: *mut c_void,
    pub internalDataPath: *const c_char,
    pub externalDataPath: *const c_char,
    pub sdkVersion: i32,
    pub instance: *mut c_void,
    pub assetManager: *mut AAssetManager,
}

#[repr(C)]
pub struct Buffer {
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    pub format: i32,
    pub bits: *mut c_void,
    pub reserved: [u32; 6],
}

pub const FORMAT_RGBA_8888: i32 = 1;
pub const EVENT_TYPE_KEY: i32 = 1;
pub const EVENT_TYPE_MOTION: i32 = 2;
pub const SOURCE_JOYSTICK: i32 = 0x0100_0010;
pub const LOG_INFO: c_int = 4;

#[link(name = "android")]
extern "C" {
    pub fn ANativeActivity_finish(activity: *mut ANativeActivity);
    pub fn AConfiguration_new() -> *mut AConfiguration;
    pub fn AConfiguration_delete(config: *mut AConfiguration);
    pub fn AConfiguration_fromAssetManager(out: *mut AConfiguration, assets: *mut AAssetManager);
    pub fn AConfiguration_getDensity(config: *mut AConfiguration) -> i32;
    pub fn AConfiguration_getLanguage(config: *mut AConfiguration, out: *mut c_char);
    pub fn AConfiguration_getUiModeNight(config: *mut AConfiguration) -> i32;

    pub fn ANativeWindow_getWidth(window: *mut ANativeWindow) -> i32;
    pub fn ANativeWindow_getHeight(window: *mut ANativeWindow) -> i32;
    pub fn ANativeWindow_acquire(window: *mut ANativeWindow);
    pub fn ANativeWindow_release(window: *mut ANativeWindow);
    pub fn ANativeWindow_setBuffersGeometry(window: *mut ANativeWindow, w: i32, h: i32, format: i32) -> i32;
    pub fn ANativeWindow_lock(window: *mut ANativeWindow, out: *mut Buffer, dirty: *mut c_void) -> i32;
    pub fn ANativeWindow_unlockAndPost(window: *mut ANativeWindow) -> i32;

    pub fn ALooper_forThread() -> *mut ALooper;
    pub fn ALooper_addFd(
        looper: *mut ALooper,
        fd: c_int,
        ident: c_int,
        events: c_int,
        callback: Option<unsafe extern "C" fn(c_int, c_int, *mut c_void) -> c_int>,
        data: *mut c_void,
    ) -> c_int;
    pub fn ALooper_removeFd(looper: *mut ALooper, fd: c_int) -> c_int;
    pub fn AInputQueue_attachLooper(
        queue: *mut AInputQueue,
        looper: *mut ALooper,
        ident: c_int,
        callback: Option<unsafe extern "C" fn(c_int, c_int, *mut c_void) -> c_int>,
        data: *mut c_void,
    );
    pub fn AInputQueue_detachLooper(queue: *mut AInputQueue);
    pub fn AInputQueue_getEvent(queue: *mut AInputQueue, out: *mut *mut AInputEvent) -> i32;
    pub fn AInputQueue_preDispatchEvent(queue: *mut AInputQueue, event: *mut AInputEvent) -> i32;
    pub fn AInputQueue_finishEvent(queue: *mut AInputQueue, event: *mut AInputEvent, handled: c_int);

    pub fn AInputEvent_getType(event: *const AInputEvent) -> i32;
    pub fn AInputEvent_getSource(event: *const AInputEvent) -> i32;
    pub fn AKeyEvent_getAction(event: *const AInputEvent) -> i32;
    pub fn AKeyEvent_getKeyCode(event: *const AInputEvent) -> i32;
    pub fn AKeyEvent_getRepeatCount(event: *const AInputEvent) -> i32;
    pub fn AMotionEvent_getAxisValue(event: *const AInputEvent, axis: i32, index: usize) -> f32;
    pub fn AMotionEvent_getPressure(event: *const AInputEvent, index: usize) -> f32;

    pub fn ASensorManager_getInstance() -> *mut ASensorManager;
    pub fn ASensorManager_getDefaultSensor(manager: *mut ASensorManager, kind: c_int) -> *const ASensor;
    pub fn ASensorManager_createEventQueue(
        manager: *mut ASensorManager,
        looper: *mut ALooper,
        ident: c_int,
        callback: Option<unsafe extern "C" fn(c_int, c_int, *mut c_void) -> c_int>,
        data: *mut c_void,
    ) -> *mut ASensorEventQueue;
    pub fn ASensorManager_destroyEventQueue(manager: *mut ASensorManager, queue: *mut ASensorEventQueue) -> c_int;
    pub fn ASensorEventQueue_enableSensor(queue: *mut ASensorEventQueue, sensor: *const ASensor) -> c_int;
    pub fn ASensorEventQueue_disableSensor(queue: *mut ASensorEventQueue, sensor: *const ASensor) -> c_int;
    pub fn ASensorEventQueue_setEventRate(queue: *mut ASensorEventQueue, sensor: *const ASensor, usec: i32) -> c_int;
    pub fn ASensorEventQueue_getEvents(queue: *mut ASensorEventQueue, events: *mut ASensorEvent, count: usize) -> isize;
    pub fn AMotionEvent_getAction(event: *const AInputEvent) -> i32;
    pub fn AMotionEvent_getPointerCount(event: *const AInputEvent) -> usize;
    pub fn AMotionEvent_getPointerId(event: *const AInputEvent, index: usize) -> i32;
    pub fn AMotionEvent_getX(event: *const AInputEvent, index: usize) -> f32;
    pub fn AMotionEvent_getY(event: *const AInputEvent, index: usize) -> f32;
}

pub const LOOPER_CALLBACK: c_int = -2;
pub const LOOPER_EVENT_INPUT: c_int = 1;

extern "C" {
    pub fn pipe(fds: *mut c_int) -> c_int;
    pub fn read(fd: c_int, buffer: *mut c_void, count: usize) -> isize;
    pub fn write(fd: c_int, buffer: *const c_void, count: usize) -> isize;
    pub fn close(fd: c_int) -> c_int;
}

#[link(name = "log")]
extern "C" {
    pub fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}
