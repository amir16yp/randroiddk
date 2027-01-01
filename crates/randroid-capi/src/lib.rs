//! The functions declared in `include/randroid.h`.
//!
//! Every pointer argument must be valid as the header describes it.
#![cfg(target_os = "android")]

mod controls;
mod system;
mod widgets;

use randroid::{rgb, App, Event, Frame, Gesture, Gestures, Key, Pending, PermissionState, Request, Response, Touch};
use std::{
    collections::VecDeque,
    ffi::{c_char, c_int, c_long, c_void, CStr},
    sync::{Mutex, MutexGuard},
};

pub struct RdApp {
    app: &'static App,
    events: Mutex<VecDeque<Event>>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RdTouch {
    kind: c_int,
    id: c_int,
    x: f32,
    y: f32,
}

#[repr(C)]
pub struct RdBattery {
    percent: c_int,
    charging: bool,
    saver: bool,
}

pub struct RdRequest {
    pending: Pending<Result<Response, String>>,
    /// Status and NUL terminated body, once it is in.
    answer: Option<(c_int, Vec<u8>)>,
    headers: Vec<(String, String)>,
}

#[repr(C)]
pub struct RdResponse {
    status: c_int,
    body: *const u8,
    length: usize,
}

// The app handle is opaque to C.
#[allow(improper_ctypes)]
extern "C" {
    fn randroid_main(app: *mut RdApp);
}

randroid::main!(entry);

fn entry(app: &App) {
    // `entry` outlives everything the C side does with it.
    let app: &'static App = unsafe { &*std::ptr::from_ref(app) };
    let mut handle = RdApp { app, events: Mutex::default() };
    unsafe { randroid_main(&mut handle) }
}

unsafe fn text<'a>(pointer: *const c_char) -> std::borrow::Cow<'a, str> {
    if pointer.is_null() {
        return "".into();
    }
    CStr::from_ptr(pointer).to_string_lossy()
}

unsafe fn bytes<'a>(pointer: *const u8, length: usize) -> &'a [u8] {
    if pointer.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(pointer, length)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Copies what fits into a C buffer and returns the full length.
unsafe fn copy_out(data: &[u8], buffer: *mut u8, size: usize) -> c_long {
    let length = data.len().min(size);
    if length > 0 && !buffer.is_null() {
        std::ptr::copy_nonoverlapping(data.as_ptr(), buffer, length);
    }
    data.len() as c_long
}

/// As [`copy_out`], always NUL terminated.
unsafe fn string_out(value: &str, buffer: *mut u8, size: usize) -> c_long {
    if size > 0 && !buffer.is_null() {
        let mut length = value.len().min(size - 1);
        while !value.is_char_boundary(length) {
            length -= 1;
        }
        std::ptr::copy_nonoverlapping(value.as_ptr(), buffer, length);
        buffer.add(length).write(0);
    }
    value.len() as c_long
}

#[no_mangle]
pub unsafe extern "C" fn rd_running(app: *mut RdApp) -> bool {
    (*app).app.running()
}

#[no_mangle]
pub unsafe extern "C" fn rd_log(message: *const c_char) {
    randroid::log(&text(message));
}

#[no_mangle]
pub unsafe extern "C" fn rd_draw(
    app: *mut RdApp,
    paint: unsafe extern "C" fn(*mut c_void, *mut c_void),
    user: *mut c_void,
) -> bool {
    (*app).app.draw(|frame| paint(std::ptr::from_mut(frame).cast(), user))
}

#[no_mangle]
pub unsafe extern "C" fn rd_width(frame: *const Frame) -> c_int {
    (*frame).width()
}

#[no_mangle]
pub unsafe extern "C" fn rd_height(frame: *const Frame) -> c_int {
    (*frame).height()
}

#[no_mangle]
pub unsafe extern "C" fn rd_clear(frame: *mut Frame, color: u32) {
    let [r, g, b, _] = color.to_le_bytes();
    (*frame).clear(rgb(r, g, b));
}

#[no_mangle]
pub unsafe extern "C" fn rd_fill_rect(frame: *mut Frame, x: c_int, y: c_int, w: c_int, h: c_int, color: u32) {
    (*frame).fill_rect(x, y, w, h, color);
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RdEvent {
    kind_of_event: c_int,
    kind: c_int,
    id: c_int,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    key: c_int,
    down: bool,
    repeat: bool,
}

/// In the order of the `RD_KEY_` constants, which start at 256.
const KEYS: [Key; 25] = [
    Key::Up, Key::Down, Key::Left, Key::Right, Key::Enter, Key::Space, Key::Escape, Key::Tab, Key::Backspace,
    Key::Shift, Key::Ctrl, Key::Alt, Key::Back, Key::PadA, Key::PadB, Key::PadX, Key::PadY, Key::PadL1,
    Key::PadR1, Key::PadL2, Key::PadR2, Key::PadThumbLeft, Key::PadThumbRight, Key::PadStart, Key::PadSelect,
];

fn key_code(key: Key) -> c_int {
    match key {
        Key::Char(c) => c as c_int,
        _ => KEYS.iter().position(|&k| k == key).map_or(0, |i| 256 + i as c_int),
    }
}

fn key_from(code: c_int) -> Option<Key> {
    match u8::try_from(code) {
        Ok(c) => Some(Key::Char(char::from(c.to_ascii_lowercase()))),
        Err(_) => usize::try_from(code - 256).ok().and_then(|i| KEYS.get(i).copied()),
    }
}

const TOUCHES: [Touch; 4] = [Touch::Down, Touch::Move, Touch::Up, Touch::Cancel];

fn touch_code(kind: Touch) -> c_int {
    TOUCHES.iter().position(|&t| t == kind).unwrap_or(0) as c_int
}

fn to_c(event: Event) -> RdEvent {
    let empty = RdEvent::default();
    match event {
        Event::Touch { kind, id, x, y } => RdEvent { kind: touch_code(kind), id, x, y, ..empty },
        Event::Key { key, down, repeat } => RdEvent { kind_of_event: 1, key: key_code(key), down, repeat, ..empty },
        Event::Hover { x, y } => RdEvent { kind_of_event: 2, x, y, ..empty },
        Event::Scroll { x, y, dx, dy } => RdEvent { kind_of_event: 3, x, y, dx, dy, ..empty },
    }
}

impl RdApp {
    fn pump(&self) -> MutexGuard<'_, VecDeque<Event>> {
        let mut queue = lock(&self.events);
        queue.extend(self.app.events());
        while queue.len() > 1024 {
            queue.pop_front();
        }
        queue
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_next_event(app: *mut RdApp, out: *mut RdEvent) -> bool {
    let event = (*app).pump().pop_front();
    event.map(|e| out.write(to_c(e))).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn rd_next_touch(app: *mut RdApp, out: *mut RdTouch) -> bool {
    let mut queue = (*app).pump();
    let at = queue.iter().position(|e| matches!(e, Event::Touch { .. }));
    let Some(Event::Touch { kind, id, x, y }) = at.and_then(|i| queue.remove(i)) else { return false };
    out.write(RdTouch { kind: touch_code(kind), id, x, y });
    true
}

#[repr(C)]
pub struct RdGamepad([f32; 8]);

#[no_mangle]
pub unsafe extern "C" fn rd_key_down(app: *mut RdApp, key: c_int) -> bool {
    key_from(key).is_some_and(|k| (*app).app.key_down(k))
}

#[no_mangle]
pub unsafe extern "C" fn rd_key_pressed(app: *mut RdApp, key: c_int) -> bool {
    key_from(key).is_some_and(|k| (*app).app.key_pressed(k))
}

#[no_mangle]
pub unsafe extern "C" fn rd_key_released(app: *mut RdApp, key: c_int) -> bool {
    key_from(key).is_some_and(|k| (*app).app.key_released(k))
}

#[no_mangle]
pub unsafe extern "C" fn rd_gamepad(app: *mut RdApp, out: *mut RdGamepad) {
    let p = (*app).app.gamepad();
    out.write(RdGamepad([p.left.0, p.left.1, p.right.0, p.right.1, p.left_trigger, p.right_trigger, p.dpad.0, p.dpad.1]));
}

#[no_mangle]
pub unsafe extern "C" fn rd_dead_zone(x: *mut f32, y: *mut f32) {
    (*x, *y) = randroid::dead_zone(*x, *y);
}

#[repr(C)]
pub struct RdFinger {
    id: c_int,
    x: f32,
    y: f32,
    pressure: f32,
}

#[no_mangle]
pub unsafe extern "C" fn rd_fingers(app: *mut RdApp, out: *mut RdFinger, max: usize) -> usize {
    let fingers = (*app).app.fingers();
    for (i, f) in fingers.iter().take(max).enumerate() {
        out.add(i).write(RdFinger { id: f.id, x: f.x, y: f.y, pressure: f.pressure });
    }
    fingers.len()
}

#[repr(C)]
#[derive(Default)]
pub struct RdGesture {
    kind: c_int,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    scale: f32,
}

#[no_mangle]
pub extern "C" fn rd_gestures_new() -> *mut Gestures {
    Box::into_raw(Box::default())
}

#[no_mangle]
pub unsafe extern "C" fn rd_gestures_free(gestures: *mut Gestures) {
    if !gestures.is_null() {
        drop(Box::from_raw(gestures));
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_gestures_update(
    gestures: *mut Gestures,
    events: *const RdEvent,
    count: usize,
    seconds: f32,
    density: f32,
    out: *mut RdGesture,
    max: usize,
) -> usize {
    let events = touches(events, count);
    let found = (*gestures).update(&events, seconds, density);
    let written = found.len().min(max);
    for (i, gesture) in found.into_iter().take(max).enumerate() {
        out.add(i).write(match gesture {
            Gesture::Tap { x, y } => RdGesture { kind: 0, x, y, ..RdGesture::default() },
            Gesture::LongPress { x, y } => RdGesture { kind: 1, x, y, ..RdGesture::default() },
            Gesture::Swipe { dx, dy } => RdGesture { kind: 2, dx, dy, ..RdGesture::default() },
            Gesture::Pinch { scale, x, y } => RdGesture { kind: 3, x, y, scale, ..RdGesture::default() },
        });
    }
    written
}

#[no_mangle]
pub unsafe extern "C" fn rd_has_permission(app: *mut RdApp, name: *const c_char) -> bool {
    (*app).app.permission(&text(name)) == PermissionState::Granted
}

#[no_mangle]
pub unsafe extern "C" fn rd_request_permission(app: *mut RdApp, name: *const c_char) {
    (*app).app.request_permission(&text(name));
}

#[no_mangle]
pub unsafe extern "C" fn rd_vibrate(app: *mut RdApp, milliseconds: u32) {
    (*app).app.vibrate(milliseconds);
}

#[no_mangle]
pub unsafe extern "C" fn rd_battery(app: *mut RdApp, out: *mut RdBattery) -> bool {
    let battery = (*app).app.battery();
    if let Some(b) = battery {
        out.write(RdBattery { percent: b.percent.into(), charging: b.charging, saver: b.saver });
    }
    battery.is_some()
}

#[no_mangle]
pub unsafe extern "C" fn rd_open_url(app: *mut RdApp, url: *const c_char) -> bool {
    (*app).app.open_url(&text(url))
}

#[no_mangle]
pub unsafe extern "C" fn rd_share(app: *mut RdApp, value: *const c_char) {
    (*app).app.share(&text(value));
}

#[no_mangle]
pub unsafe extern "C" fn rd_save(app: *mut RdApp, name: *const c_char, data: *const u8, length: usize) -> bool {
    (*app).app.save(&text(name), bytes(data, length)).is_ok()
}

#[no_mangle]
pub unsafe extern "C" fn rd_load(app: *mut RdApp, name: *const c_char, buffer: *mut u8, size: usize) -> c_long {
    let Some(data) = (*app).app.load(&text(name)) else { return -1 };
    copy_out(&data, buffer, size)
}

fn send(app: &App, request: Request) -> *mut RdRequest {
    Box::into_raw(Box::new(RdRequest { pending: app.http(request), answer: None, headers: Vec::new() }))
}

#[no_mangle]
pub unsafe extern "C" fn rd_http(
    app: *mut RdApp,
    method: *const c_char,
    url: *const c_char,
    content_type: *const c_char,
    body: *const u8,
    length: usize,
) -> *mut RdRequest {
    let mut request = Request::new(&text(method), &text(url));
    if !body.is_null() {
        request = request.body(&text(content_type), bytes(body, length));
    }
    send((*app).app, request)
}

#[no_mangle]
pub unsafe extern "C" fn rd_poll(request: *mut RdRequest, out: *mut RdResponse) -> bool {
    let request = &mut *request;
    if let Some(result) = request.pending.take() {
        let (status, mut body) = match result {
            Ok(response) => {
                request.headers = response.headers;
                (c_int::from(response.status), response.body)
            }
            Err(error) => (0, error.into_bytes()),
        };
        body.push(0);
        request.answer = Some((status, body));
    }
    let Some((status, body)) = &request.answer else { return false };
    out.write(RdResponse { status: *status, body: body.as_ptr(), length: body.len() - 1 });
    true
}

#[no_mangle]
pub unsafe extern "C" fn rd_request_free(request: *mut RdRequest) {
    if !request.is_null() {
        drop(Box::from_raw(request));
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_http_new(method: *const c_char, url: *const c_char) -> *mut Request {
    Box::into_raw(Box::new(Request::new(&text(method), &text(url))))
}

#[no_mangle]
pub unsafe extern "C" fn rd_http_header(builder: *mut Request, name: *const c_char, value: *const c_char) {
    (*builder).headers.push((text(name).into_owned(), text(value).into_owned()));
}

#[no_mangle]
pub unsafe extern "C" fn rd_http_body(builder: *mut Request, content_type: *const c_char, body: *const u8, length: usize) {
    rd_http_header(builder, c"Content-Type".as_ptr(), content_type);
    (*builder).body = bytes(body, length).to_vec();
}

#[no_mangle]
pub unsafe extern "C" fn rd_http_timeout(builder: *mut Request, milliseconds: u32) {
    (*builder).timeout = std::time::Duration::from_millis(milliseconds.into());
}

#[no_mangle]
pub unsafe extern "C" fn rd_http_max_bytes(builder: *mut Request, limit: usize) {
    (*builder).max_bytes = limit;
}

#[no_mangle]
pub unsafe extern "C" fn rd_http_send(app: *mut RdApp, builder: *mut Request) -> *mut RdRequest {
    send((*app).app, *Box::from_raw(builder))
}

#[no_mangle]
pub unsafe extern "C" fn rd_response_header(
    request: *const RdRequest,
    name: *const c_char,
    buffer: *mut u8,
    size: usize,
) -> c_long {
    let name = text(name);
    let found = (*request).headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(&name));
    found.map_or(-1, |(_, value)| string_out(value, buffer, size))
}

/// The touches in an array of C events, which is all that gestures and controls use.
unsafe fn touches(events: *const RdEvent, count: usize) -> Vec<Event> {
    let events: &[RdEvent] = if count == 0 { &[] } else { std::slice::from_raw_parts(events, count) };
    events
        .iter()
        .filter(|e| e.kind_of_event == 0)
        .filter_map(|e| {
            let kind = *TOUCHES.get(usize::try_from(e.kind).ok()?)?;
            Some(Event::Touch { kind, id: e.id, x: e.x, y: e.y })
        })
        .collect()
}
