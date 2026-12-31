use crate::{
    jni::{Java, TextField},
    permission_names, sys, utf16_index, Event, Frame, InputKind, Insets, Metrics, PermissionState, TextInput,
    Touch,
};
use std::{
    any::Any,
    collections::HashMap,
    ffi::{c_int, c_void, CString},
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicI32, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// Writes a line to logcat under the tag `randroid`.
pub fn log(message: &str) {
    let text = CString::new(message.replace('\0', " ")).unwrap_or_default();
    unsafe { sys::__android_log_write(sys::LOG_INFO, c"randroid".as_ptr(), text.as_ptr()) };
}

/// The visible surface, borrowed for the duration of [`App::with_window`].
pub struct NativeWindow(*mut sys::ANativeWindow);

// ANativeWindow is reference counted and safe to use from any one thread at a
// time, which the surrounding Mutex guarantees.
unsafe impl Send for NativeWindow {}

impl NativeWindow {
    /// The underlying `ANativeWindow*`, for EGL and Vulkan.
    pub fn as_ptr(&self) -> *mut c_void {
        self.0.cast()
    }

    pub fn width(&self) -> i32 {
        unsafe { sys::ANativeWindow_getWidth(self.0) }
    }

    pub fn height(&self) -> i32 {
        unsafe { sys::ANativeWindow_getHeight(self.0) }
    }
}

/// A renderer's per-window state. It is dropped before the window goes away.
pub type Attachment = Option<Box<dyn Any + Send>>;

struct Slot {
    // Declared first so it is dropped while the window is still alive.
    attachment: Attachment,
    window: NativeWindow,
}

impl Drop for NativeWindow {
    fn drop(&mut self) {
        unsafe { sys::ANativeWindow_release(self.0) };
    }
}

#[derive(Default)]
struct Shared {
    running: AtomicBool,
    resumed: AtomicBool,
    window: Mutex<Option<Slot>>,
    metrics: Mutex<Option<Metrics>>,
    events: Mutex<Vec<Event>>,
    /// Write end of the pipe that wakes the UI thread; 0 if there is none.
    to_ui: AtomicI32,
    commands: Mutex<Vec<Command>>,
    input: Mutex<InputShared>,
    /// Permissions asked for in this run; true while the dialog is up.
    asked: Mutex<HashMap<String, bool>>,
    java: std::sync::OnceLock<Java>,
    sdk: AtomicI32,
}

/// Work only the UI thread may do.
enum Command {
    LightBars(bool),
    StartInput { generation: u32, text: String, cursor: usize, kind: InputKind },
    SetText { generation: u32, text: String },
    SetCursor(usize),
    PollInput,
    StopInput,
    Request(Vec<String>),
}

#[derive(Default)]
struct InputShared {
    /// Bumped whenever the app replaces the text, so stale reads are ignored.
    generation: u32,
    latest: Option<TextInput>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Handle given to the app's entry function.
#[derive(Clone)]
pub struct App(Arc<Shared>);

impl App {
    /// False once the activity is being destroyed; return from your loop then.
    pub fn running(&self) -> bool {
        self.0.running.load(Ordering::Acquire)
    }

    /// Takes the input received since the last call.
    pub fn events(&self) -> Vec<Event> {
        std::mem::take(&mut *lock(&self.0.events))
    }

    /// Screen density, system bar insets and theme.
    pub fn metrics(&self) -> Metrics {
        lock(&self.0.metrics).unwrap_or(Metrics { density: 1.0, insets: Insets::default(), dark: false, rtl: false })
    }

    fn send(&self, command: Command) {
        let fd = self.0.to_ui.load(Ordering::Acquire);
        if fd > 0 {
            let mut queue = lock(&self.0.commands);
            queue.push(command);
            // One byte per batch is enough to wake the UI thread.
            if queue.len() == 1 {
                let byte = 1u8;
                unsafe { sys::write(fd, ptr::from_ref(&byte).cast(), 1) };
            }
        }
    }

    /// Java access, for [`crate::text`].
    pub(crate) fn java(&self) -> &Java {
        self.0.java.get().expect("set before the app thread starts")
    }

    /// Asks for dark status and navigation bar icons, for light backgrounds.
    pub fn set_light_system_bars(&self, light: bool) {
        self.send(Command::LightBars(light));
    }

    fn next_generation(&self) -> u32 {
        let mut input = lock(&self.0.input);
        input.generation += 1;
        input.latest = None;
        input.generation
    }

    /// Shows the keyboard, editing `text` with the cursor at byte `cursor`.
    /// Any script and input method works.
    pub fn start_text_input(&self, text: &str, cursor: usize, kind: InputKind) {
        let generation = self.next_generation();
        self.send(Command::StartInput {
            generation,
            text: text.to_owned(),
            cursor: utf16_index(text, cursor),
            kind,
        });
    }

    /// Replaces the text being edited and puts the cursor at its end.
    pub fn set_input_text(&self, text: &str) {
        let generation = self.next_generation();
        self.send(Command::SetText { generation, text: text.to_owned() });
    }

    pub fn set_input_cursor(&self, text: &str, cursor: usize) {
        self.send(Command::SetCursor(utf16_index(text, cursor)));
    }

    /// The text as the keyboard last left it. Call once a frame while editing.
    pub fn text_input(&self) -> Option<TextInput> {
        self.send(Command::PollInput);
        let mut input = lock(&self.0.input);
        let state = input.latest.clone();
        if let Some(latest) = &mut input.latest {
            latest.submitted = false;
        }
        state
    }

    pub fn stop_text_input(&self) {
        self.next_generation();
        self.send(Command::StopInput);
    }

    /// Where a permission stands. Takes short names such as `"camera"`; see
    /// [`permission_names`].
    pub fn permission(&self, name: &str) -> PermissionState {
        let mut names = permission_names(name);
        // Before Android 13, notifications needed no permission.
        if self.0.sdk.load(Ordering::Relaxed) < 33 {
            names.retain(|n| n != "android.permission.POST_NOTIFICATIONS");
            if names.is_empty() {
                return PermissionState::Granted;
            }
        }
        // For location, approximate access alone is still access.
        if names.iter().any(|n| self.java().is_granted(n)) {
            return PermissionState::Granted;
        }
        let asked = lock(&self.0.asked);
        match names.first().and_then(|n| asked.get(n)) {
            Some(true) => PermissionState::Pending,
            Some(false) => PermissionState::Denied,
            None => PermissionState::NotAsked,
        }
    }

    /// Shows the system dialog. It returns at once; watch [`App::permission`].
    /// The permission must also be listed in `Cargo.toml`, or Android refuses
    /// it without asking.
    pub fn request_permission(&self, name: &str) {
        if self.permission(name) == PermissionState::Granted {
            return;
        }
        let names = permission_names(name);
        lock(&self.0.asked).extend(names.iter().map(|n| (n.clone(), true)));
        self.send(Command::Request(names));
    }

    /// Lends the window to a GPU renderer. Returns `None` while nothing is
    /// visible. The window cannot be destroyed until `use_it` returns.
    pub fn with_window<R>(&self, use_it: impl FnOnce(&NativeWindow, &mut Attachment) -> R) -> Option<R> {
        if !self.0.resumed.load(Ordering::Acquire) {
            return None;
        }
        lock(&self.0.window).as_mut().map(|slot| use_it(&slot.window, &mut slot.attachment))
    }

    /// Draws and presents one frame in software, paced by the display. While
    /// there is no visible window this sleeps briefly and returns false.
    pub fn draw(&self, paint: impl FnOnce(&mut Frame)) -> bool {
        let drawn = self.with_window(|window, _| {
            let window = window.0;
            let mut buffer: sys::Buffer = unsafe { std::mem::zeroed() };
            if unsafe { sys::ANativeWindow_lock(window, &mut buffer, ptr::null_mut()) } != 0 {
                return false;
            }
            let (w, h, stride) = (buffer.width as usize, buffer.height as usize, buffer.stride as usize);
            let pixels = unsafe { std::slice::from_raw_parts_mut(buffer.bits.cast::<u32>(), stride * h) };
            // Post even if `paint` panics, so the window is not left locked.
            struct Post(*mut sys::ANativeWindow);
            impl Drop for Post {
                fn drop(&mut self) {
                    unsafe { sys::ANativeWindow_unlockAndPost(self.0) };
                }
            }
            let _post = Post(window);
            paint(&mut Frame::new(pixels, w, h, stride));
            true
        });
        if drawn != Some(true) {
            thread::sleep(Duration::from_millis(16));
        }
        drawn == Some(true)
    }
}

struct State {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    queue: *mut sys::AInputQueue,
    /// Read end of the pipe from the app thread.
    from_app: c_int,
    field: Option<(u32, TextField)>,
}

unsafe fn state<'a>(activity: *mut sys::ANativeActivity) -> &'a mut State {
    &mut *(*activity).instance.cast::<State>()
}

unsafe extern "C" fn on_resume(a: *mut sys::ANativeActivity) {
    state(a).shared.resumed.store(true, Ordering::Release);
}

unsafe extern "C" fn on_pause(a: *mut sys::ANativeActivity) {
    state(a).shared.resumed.store(false, Ordering::Release);
}

unsafe extern "C" fn on_window_created(a: *mut sys::ANativeActivity, window: *mut sys::ANativeWindow) {
    sys::ANativeWindow_acquire(window);
    sys::ANativeWindow_setBuffersGeometry(window, 0, 0, sys::FORMAT_RGBA_8888);
    *lock(&state(a).shared.window) = Some(Slot { attachment: None, window: NativeWindow(window) });
    update_metrics(a);
}

unsafe extern "C" fn on_window_destroyed(a: *mut sys::ANativeActivity, _: *mut sys::ANativeWindow) {
    // Blocks until any frame in progress has been posted.
    lock(&state(a).shared.window).take();
}

/// Must run on the UI thread.
unsafe fn update_metrics(a: *mut sys::ANativeActivity) {
    let config = sys::AConfiguration_new();
    sys::AConfiguration_fromAssetManager(config, (*a).assetManager);
    let dpi = sys::AConfiguration_getDensity(config);
    let dark = sys::AConfiguration_getUiModeNight(config) == 2;
    let mut language = [0 as std::ffi::c_char; 2];
    sys::AConfiguration_getLanguage(config, language.as_mut_ptr());
    let rtl = matches!(&language.map(|c| c as u8), b"he" | b"iw" | b"ar" | b"fa" | b"ur" | b"yi" | b"ji");
    sys::AConfiguration_delete(config);

    let mut metrics = lock(&state(a).shared.metrics);
    let previous = metrics.map(|m| m.insets).unwrap_or_default();
    *metrics = Some(Metrics {
        // Values of 0 and 0xffff and up mean "unspecified".
        density: if (1..0xfffe).contains(&dpi) { dpi as f32 / 160.0 } else { 1.0 },
        insets: state(a).shared.java.get().and_then(Java::system_insets).unwrap_or(previous),
        dark,
        rtl,
    });
}

unsafe extern "C" fn on_focus(a: *mut sys::ANativeActivity, focused: c_int) {
    // Focus returning means any permission dialog has been answered.
    if focused != 0 {
        lock(&state(a).shared.asked).values_mut().for_each(|pending| *pending = false);
    }
    update_metrics(a);
}

unsafe extern "C" fn on_content_rect(a: *mut sys::ANativeActivity, _: *const c_void) {
    update_metrics(a);
}

unsafe extern "C" fn on_window_resized(a: *mut sys::ANativeActivity, _: *mut sys::ANativeWindow) {
    update_metrics(a);
}

unsafe extern "C" fn on_config_changed(a: *mut sys::ANativeActivity) {
    update_metrics(a);
}

/// Runs on the UI thread whenever input is waiting. Every event must be
/// finished promptly or Android declares the app unresponsive.
unsafe extern "C" fn on_input(_fd: c_int, _events: c_int, data: *mut c_void) -> c_int {
    let state = &mut *data.cast::<State>();
    let mut event = ptr::null_mut();
    while sys::AInputQueue_getEvent(state.queue, &mut event) >= 0 {
        if sys::AInputQueue_preDispatchEvent(state.queue, event) != 0 {
            continue;
        }
        let mut handled = 0;
        if sys::AInputEvent_getType(event) == sys::EVENT_TYPE_MOTION {
            let action = sys::AMotionEvent_getAction(event);
            let acting = ((action >> 8) & 0xff) as usize;
            let (kind, only) = match action & 0xff {
                0 => (Some(Touch::Down), None),
                5 => (Some(Touch::Down), Some(acting)),
                1 => (Some(Touch::Up), None),
                3 => (Some(Touch::Cancel), None),
                6 => (Some(Touch::Up), Some(acting)),
                2 => (Some(Touch::Move), None),
                _ => (None, None),
            };
            if let Some(kind) = kind {
                handled = 1;
                let mut events = lock(&state.shared.events);
                for i in 0..sys::AMotionEvent_getPointerCount(event) {
                    // Drop input rather than grow forever if the app stops polling.
                    if only.is_none_or(|o| o == i) && events.len() < 1024 {
                        events.push(Event::Touch {
                            kind,
                            id: sys::AMotionEvent_getPointerId(event, i),
                            x: sys::AMotionEvent_getX(event, i),
                            y: sys::AMotionEvent_getY(event, i),
                        });
                    }
                }
            }
        }
        sys::AInputQueue_finishEvent(state.queue, event, handled);
    }
    1 // keep receiving
}

unsafe extern "C" fn on_queue_created(a: *mut sys::ANativeActivity, queue: *mut sys::AInputQueue) {
    let data = (*a).instance;
    state(a).queue = queue;
    sys::AInputQueue_attachLooper(queue, sys::ALooper_forThread(), 0, Some(on_input), data);
}

unsafe extern "C" fn on_queue_destroyed(a: *mut sys::ANativeActivity, queue: *mut sys::AInputQueue) {
    sys::AInputQueue_detachLooper(queue);
    state(a).queue = ptr::null_mut();
}

/// Runs on the UI thread, which is the only one allowed to touch views.
unsafe extern "C" fn on_request(fd: c_int, _events: c_int, data: *mut c_void) -> c_int {
    let activity = data.cast::<sys::ANativeActivity>();
    let mut byte = 0u8;
    sys::read(fd, ptr::from_mut(&mut byte).cast(), 1);
    let state = state(activity);
    let shared = state.shared.clone();
    let Some(java) = shared.java.get() else { return 1 };
    let commands = std::mem::take(&mut *lock(&shared.commands));
    for command in commands {
        match command {
            Command::LightBars(light) => java.set_light_bars(light),
            Command::StartInput { generation, text, cursor, kind } => {
                if let Some((_, old)) = state.field.take() {
                    java.close_field(old);
                }
                state.field = java.open_field(&text, cursor, kind).map(|f| (generation, f));
            }
            Command::SetText { generation, text } => {
                if let Some((current, field)) = &mut state.field {
                    *current = generation;
                    java.set_text(field, &text);
                }
            }
            Command::SetCursor(cursor) => {
                if let Some((_, field)) = &mut state.field {
                    java.set_cursor(field, cursor);
                    // A tap also brings back a dismissed keyboard.
                    field.show = 5;
                }
            }
            Command::PollInput => {
                if let Some((generation, field)) = &mut state.field {
                    let read = java.read_field(field);
                    let mut input = lock(&shared.input);
                    if let (Some(mut read), true) = (read, *generation == input.generation) {
                        read.submitted |= input.latest.as_ref().is_some_and(|l| l.submitted);
                        input.latest = Some(read);
                    }
                }
                // The keyboard changes the insets without any other callback.
                update_metrics(activity);
            }
            Command::StopInput => {
                if let Some((_, field)) = state.field.take() {
                    java.close_field(field);
                }
            }
            Command::Request(names) => java.request_permissions(&names),
        }
    }
    1
}

unsafe extern "C" fn on_destroy(a: *mut sys::ANativeActivity) {
    let mut state = Box::from_raw((*a).instance.cast::<State>());
    (*a).instance = ptr::null_mut();
    state.shared.running.store(false, Ordering::Release);
    if let Some(thread) = state.thread.take() {
        let _ = thread.join();
    }
    // Closed only after the app thread can no longer write.
    let to_ui = state.shared.to_ui.load(Ordering::Acquire);
    if to_ui > 0 {
        sys::ALooper_removeFd(sys::ALooper_forThread(), state.from_app);
        sys::close(state.from_app);
        sys::close(to_ui);
    }
    if let (Some(java), Some((_, field))) = (state.shared.java.get(), state.field.take()) {
        java.close_field(field);
    }
}

/// Called by the [`main!`](crate::main) macro.
///
/// # Safety
/// `activity` must be the `ANativeActivity` Android passed to the entry point.
pub unsafe fn on_create(activity: *mut c_void, entry: fn(&App)) {
    let activity = activity.cast::<sys::ANativeActivity>();
    std::panic::set_hook(Box::new(|info| log(&info.to_string())));

    let shared = Arc::new(Shared::default());
    let native = &*activity;
    shared.sdk.store(native.sdkVersion, Ordering::Relaxed);
    match Java::new(native.vm.cast(), native.clazz.cast()) {
        Some(java) => {
            let _ = shared.java.set(java);
        }
        None => return log("could not reach Java"),
    }
    shared.running.store(true, Ordering::Release);

    let callbacks = &mut *(*activity).callbacks;
    callbacks.onResume = Some(on_resume);
    callbacks.onPause = Some(on_pause);
    callbacks.onDestroy = Some(on_destroy);
    callbacks.onWindowFocusChanged = Some(on_focus);
    callbacks.onContentRectChanged = Some(on_content_rect);
    callbacks.onNativeWindowResized = Some(on_window_resized);
    callbacks.onConfigurationChanged = Some(on_config_changed);
    callbacks.onNativeWindowCreated = Some(on_window_created);
    callbacks.onNativeWindowDestroyed = Some(on_window_destroyed);
    callbacks.onInputQueueCreated = Some(on_queue_created);
    callbacks.onInputQueueDestroyed = Some(on_queue_destroyed);

    let mut fds = [0; 2];
    if sys::pipe(fds.as_mut_ptr()) == 0 {
        sys::ALooper_addFd(
            sys::ALooper_forThread(),
            fds[0],
            sys::LOOPER_CALLBACK,
            sys::LOOPER_EVENT_INPUT,
            Some(on_request),
            activity.cast(),
        );
        shared.to_ui.store(fds[1], Ordering::Release);
    }

    let app = App(shared.clone());
    // If the app returns or panics on its own, close the activity rather than
    // leave a frozen screen. on_destroy joins this thread, so the pointer
    // outlives it.
    let address = activity as usize;
    let thread = thread::spawn(move || {
        // Stays attached until the thread ends.
        app.java().attach();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| entry(&app)));
        if app.running() {
            sys::ANativeActivity_finish(address as *mut sys::ANativeActivity);
        }
    });
    let state = State { shared, thread: Some(thread), queue: ptr::null_mut(), from_app: fds[0], field: None };
    (*activity).instance = Box::into_raw(Box::new(state)).cast();
}
