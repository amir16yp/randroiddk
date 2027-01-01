use crate::{
    jni::{Java, TextField},
    dead_zone, permission_names, sys, utf16_index, Event, Finger, Frame, Gamepad, InputKind, Insets, Key, Metrics,
    PermissionState, TextInput, Touch,
};
use std::{
    any::Any,
    collections::{HashMap, HashSet},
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
    controls: Mutex<Controls>,
    /// A text field is up, so keys belong to it.
    typing: AtomicBool,
    capture_back: AtomicBool,
    sensor_queue: std::sync::atomic::AtomicPtr<c_void>,
}

/// What is held, moved or measured right now.
#[derive(Default)]
struct Controls {
    keys: HashSet<Key>,
    /// Edges since the last frame began, and those the current frame sees.
    new_presses: HashSet<Key>,
    new_releases: HashSet<Key>,
    presses: HashSet<Key>,
    releases: HashSet<Key>,
    pad: Gamepad,
    fingers: Vec<Finger>,
    sensors_wanted: bool,
    acceleration: Option<[f32; 3]>,
    rotation: Option<[f32; 3]>,
}

/// Work only the UI thread may do.
enum Command {
    LightBars(bool),
    StartInput { generation: u32, text: String, cursor: usize, kind: InputKind },
    SetText { generation: u32, text: String },
    SetCursor(usize),
    PollInput,
    StopInput,
    Sensors,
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

    /// True while a keyboard key or gamepad button is held.
    pub fn key_down(&self, key: Key) -> bool {
        lock(&self.0.controls).keys.contains(&key)
    }

    /// True if the key went down since the previous frame began, even if it is
    /// already up again. It stays true for the whole frame. Frames are those of
    /// [`App::with_window`], which [`App::draw`] and the GPU renderers use.
    pub fn key_pressed(&self, key: Key) -> bool {
        lock(&self.0.controls).presses.contains(&key)
    }

    /// As [`App::key_pressed`], for letting go.
    pub fn key_released(&self, key: Key) -> bool {
        lock(&self.0.controls).releases.contains(&key)
    }

    /// Sticks and triggers; all zero without a gamepad.
    pub fn gamepad(&self) -> Gamepad {
        lock(&self.0.controls).pad
    }

    /// The fingers on the screen now.
    pub fn fingers(&self) -> Vec<Finger> {
        lock(&self.0.controls).fingers.clone()
    }

    /// While true, back only sends [`Key::Back`] and does not close the app.
    pub fn capture_back(&self, capture: bool) {
        self.0.capture_back.store(capture, Ordering::Release);
    }

    /// Turns the motion sensors on or off. They cost battery, and pause by
    /// themselves in the background.
    pub fn use_motion_sensors(&self, on: bool) {
        lock(&self.0.controls).sensors_wanted = on;
        self.send(Command::Sensors);
    }

    /// Metres per second squared along the screen's right, up and out axes,
    /// gravity included.
    pub fn acceleration(&self) -> Option<[f32; 3]> {
        lock(&self.0.controls).acceleration
    }

    /// Radians per second about the same axes.
    pub fn rotation_rate(&self) -> Option<[f32; 3]> {
        lock(&self.0.controls).rotation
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
        self.0.typing.store(true, Ordering::Release);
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
        self.0.typing.store(false, Ordering::Release);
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
        {
            let mut controls = lock(&self.0.controls);
            controls.presses = std::mem::take(&mut controls.new_presses);
            controls.releases = std::mem::take(&mut controls.new_releases);
        }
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
    sensors: *mut sys::ASensorEventQueue,
}

unsafe fn state<'a>(activity: *mut sys::ANativeActivity) -> &'a mut State {
    &mut *(*activity).instance.cast::<State>()
}

unsafe extern "C" fn on_resume(a: *mut sys::ANativeActivity) {
    state(a).shared.resumed.store(true, Ordering::Release);
    set_sensors(state(a), true);
}

unsafe extern "C" fn on_pause(a: *mut sys::ANativeActivity) {
    state(a).shared.resumed.store(false, Ordering::Release);
    set_sensors(state(a), false);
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
    } else {
        // Releases that happen elsewhere are never reported here.
        let mut controls = lock(&state(a).shared.controls);
        controls.keys.clear();
        controls.new_presses.clear();
        controls.new_releases.clear();
        controls.fingers.clear();
        controls.pad = Gamepad::default();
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
        let handled = match sys::AInputEvent_getType(event) {
            sys::EVENT_TYPE_MOTION => on_motion(&state.shared, event),
            sys::EVENT_TYPE_KEY => on_key(&state.shared, event),
            _ => false,
        };
        sys::AInputQueue_finishEvent(state.queue, event, c_int::from(handled));
    }
    1 // keep receiving
}

/// Drops input rather than grow forever if the app stops polling.
fn push(shared: &Shared, event: Event) {
    let mut events = lock(&shared.events);
    if events.len() < 1024 {
        events.push(event);
    }
}

unsafe fn on_key(shared: &Shared, event: *mut sys::AInputEvent) -> bool {
    let Some(key) = Key::from_code(sys::AKeyEvent_getKeyCode(event)) else { return false };
    let down = match sys::AKeyEvent_getAction(event) {
        0 => true,
        1 => false,
        _ => return false,
    };
    {
        let mut controls = lock(&shared.controls);
        // Repeats find the key already held, so they are not new presses.
        if down {
            if controls.keys.insert(key) {
                controls.new_presses.insert(key);
            }
        } else if controls.keys.remove(&key) {
            controls.new_releases.insert(key);
        }
    }
    push(shared, Event::Key { key, down, repeat: down && sys::AKeyEvent_getRepeatCount(event) > 0 });
    // Unhandled keys go on to the views: that is how typing reaches a text
    // field, and how back closes the app.
    match key {
        Key::Back => shared.capture_back.load(Ordering::Acquire),
        _ => !shared.typing.load(Ordering::Acquire),
    }
}

unsafe fn on_motion(shared: &Shared, event: *mut sys::AInputEvent) -> bool {
    let source = sys::AInputEvent_getSource(event);
    let action = sys::AMotionEvent_getAction(event);
    let axis = |a: i32| sys::AMotionEvent_getAxisValue(event, a, 0);
    let position = || (sys::AMotionEvent_getX(event, 0), sys::AMotionEvent_getY(event, 0));

    if source & sys::SOURCE_JOYSTICK == sys::SOURCE_JOYSTICK {
        // X, Y; Z, RZ; triggers, which some pads report as brake and gas; hat.
        lock(&shared.controls).pad = Gamepad {
            left: dead_zone(axis(0), axis(1)),
            right: dead_zone(axis(11), axis(14)),
            left_trigger: axis(17).max(axis(23)),
            right_trigger: axis(18).max(axis(22)),
            dpad: (axis(15), axis(16)),
        };
        return !shared.typing.load(Ordering::Acquire);
    }

    let acting = ((action >> 8) & 0xff) as usize;
    let (kind, only) = match action & 0xff {
        0 => (Touch::Down, None),
        5 => (Touch::Down, Some(acting)),
        1 => (Touch::Up, None),
        3 => (Touch::Cancel, None),
        6 => (Touch::Up, Some(acting)),
        2 => (Touch::Move, None),
        7 => {
            let (x, y) = position();
            push(shared, Event::Hover { x, y });
            return true;
        }
        8 => {
            let (x, y) = position();
            push(shared, Event::Scroll { x, y, dx: axis(10), dy: axis(9) });
            return true;
        }
        _ => return false,
    };
    for i in 0..sys::AMotionEvent_getPointerCount(event) {
        let id = sys::AMotionEvent_getPointerId(event, i);
        let (x, y) = (sys::AMotionEvent_getX(event, i), sys::AMotionEvent_getY(event, i));
        let pressure = sys::AMotionEvent_getPressure(event, i);
        let lifted = matches!(kind, Touch::Up | Touch::Cancel) && only.is_none_or(|o| o == i);
        {
            let fingers = &mut lock(&shared.controls).fingers;
            fingers.retain(|f| f.id != id);
            if !lifted {
                fingers.push(Finger { id, x, y, pressure });
            }
        }
        if only.is_none_or(|o| o == i) {
            push(shared, Event::Touch { kind, id, x, y });
        }
    }
    true
}

/// Starts or stops the sensors to match what is wanted. UI thread only.
unsafe fn set_sensors(state: &mut State, visible: bool) {
    let wanted = visible && lock(&state.shared.controls).sensors_wanted;
    let manager = sys::ASensorManager_getInstance();
    if manager.is_null() || (state.sensors.is_null() && !wanted) {
        return;
    }
    if state.sensors.is_null() {
        let data = Arc::as_ptr(&state.shared).cast_mut().cast();
        state.sensors = sys::ASensorManager_createEventQueue(manager, sys::ALooper_forThread(), 0, Some(on_sensor), data);
        state.shared.sensor_queue.store(state.sensors.cast(), Ordering::Release);
    }
    // Accelerometer and gyroscope.
    for kind in [1, 4] {
        let sensor = sys::ASensorManager_getDefaultSensor(manager, kind);
        if sensor.is_null() {
            continue;
        }
        if wanted {
            sys::ASensorEventQueue_enableSensor(state.sensors, sensor);
            sys::ASensorEventQueue_setEventRate(state.sensors, sensor, 16_667);
        } else {
            sys::ASensorEventQueue_disableSensor(state.sensors, sensor);
        }
    }
    if !wanted {
        let mut controls = lock(&state.shared.controls);
        (controls.acceleration, controls.rotation) = (None, None);
    }
}

unsafe extern "C" fn on_sensor(_fd: c_int, _events: c_int, data: *mut c_void) -> c_int {
    let shared = &*data.cast::<Shared>();
    let queue: *mut sys::ASensorEventQueue = shared.sensor_queue.load(Ordering::Acquire).cast();
    if queue.is_null() {
        return 1;
    }
    let mut event: sys::ASensorEvent = std::mem::zeroed();
    while sys::ASensorEventQueue_getEvents(queue, &mut event, 1) > 0 {
        let value = Some([event.data[0], event.data[1], event.data[2]]);
        match event.kind {
            1 => lock(&shared.controls).acceleration = value,
            4 => lock(&shared.controls).rotation = value,
            _ => {}
        }
    }
    1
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
            Command::Sensors => {
                let visible = shared.resumed.load(Ordering::Acquire);
                set_sensors(state, visible);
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
    if !state.sensors.is_null() {
        set_sensors(&mut state, false);
        state.shared.sensor_queue.store(ptr::null_mut(), Ordering::Release);
        sys::ASensorManager_destroyEventQueue(sys::ASensorManager_getInstance(), state.sensors);
    }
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
    let state = State { shared, thread: Some(thread), queue: ptr::null_mut(), from_app: fds[0], field: None, sensors: ptr::null_mut() };
    (*activity).instance = Box::into_raw(Box::new(state)).cast();
}
