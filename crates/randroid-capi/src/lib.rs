//! The functions declared in `include/randroid.h`.
//!
//! Every pointer argument must be valid as the header describes it.
#![cfg(target_os = "android")]

use randroid::{rgb, App, Event, Frame, Pending, PermissionState, Request, Response, Touch};
use randroid_ui::{Motion, Ui};
use std::{
    collections::VecDeque,
    ffi::{c_char, c_int, c_long, c_void, CStr},
};

pub struct RdApp {
    app: &'static App,
    touches: VecDeque<RdTouch>,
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
}

#[repr(C)]
pub struct RdResponse {
    status: c_int,
    body: *const u8,
    length: usize,
}

type Content = unsafe extern "C" fn(*mut c_void, *mut c_void);

// The app handle is opaque to C.
#[allow(improper_ctypes)]
extern "C" {
    fn randroid_main(app: *mut RdApp);
}

randroid::main!(entry);

fn entry(app: &App) {
    // `entry` outlives everything the C side does with it.
    let app: &'static App = unsafe { &*std::ptr::from_ref(app) };
    let mut handle = RdApp { app, touches: VecDeque::new() };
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

unsafe fn ui<'a>(pointer: *mut c_void) -> &'a mut Ui<'a> {
    &mut *pointer.cast()
}

fn handle(ui: &mut Ui) -> *mut c_void {
    std::ptr::from_mut(ui).cast()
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

#[no_mangle]
pub unsafe extern "C" fn rd_next_touch(app: *mut RdApp, out: *mut RdTouch) -> bool {
    let app = &mut *app;
    app.touches.extend(app.app.events().into_iter().filter_map(|event| {
        let Event::Touch { kind, id, x, y } = event else { return None };
        let kind = match kind {
            Touch::Down => 0,
            Touch::Move => 1,
            Touch::Up => 2,
            Touch::Cancel => 3,
        };
        Some(RdTouch { kind, id, x, y })
    }));
    app.touches.pop_front().map(|touch| out.write(touch)).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn rd_run_ui(app: *mut RdApp, build: Content, user: *mut c_void) {
    randroid_ui::run((*app).app, |u| build(handle(u), user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_set_motion(u: *mut c_void, motion: c_int) {
    let all = [Motion::Off, Motion::Smooth, Motion::Snappy, Motion::Bouncy, Motion::Gentle];
    ui(u).set_motion(usize::try_from(motion).ok().and_then(|i| all.get(i).copied()).unwrap_or_default());
}

#[no_mangle]
pub unsafe extern "C" fn rd_top_bar(u: *mut c_void, title: *const c_char) {
    ui(u).top_bar(&text(title));
}

#[no_mangle]
pub unsafe extern "C" fn rd_sidebar(u: *mut c_void, id: *const c_char, width: f32, content: Content, user: *mut c_void) {
    ui(u).sidebar(&text(id), width, |u| content(handle(u), user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_card(u: *mut c_void, content: Content, user: *mut c_void) {
    ui(u).card(|u| content(handle(u), user));
}

macro_rules! texts {
    ($($name:ident => $method:ident),*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $name(u: *mut c_void, value: *const c_char) {
            ui(u).$method(&text(value));
        }
    )*};
}
texts!(rd_title => title, rd_heading => heading, rd_label => label, rd_toast => toast);

#[no_mangle]
pub unsafe extern "C" fn rd_button(u: *mut c_void, label: *const c_char) -> bool {
    ui(u).button(&text(label))
}

#[no_mangle]
pub unsafe extern "C" fn rd_button_secondary(u: *mut c_void, label: *const c_char) -> bool {
    ui(u).button_secondary(&text(label))
}

#[no_mangle]
pub unsafe extern "C" fn rd_list_item(u: *mut c_void, label: *const c_char, selected: bool) -> bool {
    ui(u).list_item(&text(label), selected)
}

#[no_mangle]
pub unsafe extern "C" fn rd_toggle(u: *mut c_void, label: *const c_char, on: *mut bool) -> bool {
    ui(u).toggle(&text(label), &mut *on)
}

#[no_mangle]
pub unsafe extern "C" fn rd_checkbox(u: *mut c_void, label: *const c_char, on: *mut bool) -> bool {
    ui(u).checkbox(&text(label), &mut *on)
}

#[no_mangle]
pub unsafe extern "C" fn rd_slider(u: *mut c_void, value: *mut f32, min: f32, max: f32) -> bool {
    ui(u).slider(&mut *value, min..=max)
}

#[no_mangle]
pub unsafe extern "C" fn rd_progress(u: *mut c_void, fraction: f32) {
    ui(u).progress(fraction);
}

#[no_mangle]
pub unsafe extern "C" fn rd_divider(u: *mut c_void) {
    ui(u).divider();
}

#[no_mangle]
pub unsafe extern "C" fn rd_spinner(u: *mut c_void) {
    ui(u).spinner();
}

#[no_mangle]
pub unsafe extern "C" fn rd_text_field(
    u: *mut c_void,
    id: *const c_char,
    buffer: *mut u8,
    size: usize,
    placeholder: *const c_char,
) -> bool {
    if size == 0 {
        return false;
    }
    let held = std::slice::from_raw_parts_mut(buffer, size);
    let end = held.iter().position(|&b| b == 0).unwrap_or(size - 1);
    let mut value = String::from_utf8_lossy(&held[..end]).into_owned();
    let response = ui(u).text_field(&text(id), &mut value, &text(placeholder));
    if response.changed {
        // Cut on a character boundary if it does not fit.
        let mut length = value.len().min(size - 1);
        while !value.is_char_boundary(length) {
            length -= 1;
        }
        held[..length].copy_from_slice(&value.as_bytes()[..length]);
        held[length] = 0;
    }
    response.submitted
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
    let length = data.len().min(size);
    if length > 0 && !buffer.is_null() {
        std::ptr::copy_nonoverlapping(data.as_ptr(), buffer, length);
    }
    data.len() as c_long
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
    Box::into_raw(Box::new(RdRequest { pending: (*app).app.http(request), answer: None }))
}

#[no_mangle]
pub unsafe extern "C" fn rd_poll(request: *mut RdRequest, out: *mut RdResponse) -> bool {
    let request = &mut *request;
    if let Some(result) = request.pending.take() {
        let (status, mut body) = match result {
            Ok(response) => (c_int::from(response.status), response.body),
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
