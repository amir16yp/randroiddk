//! Screen, text, GPU, device, storage and threads.

use super::{bytes, copy_out, string_out, text, RdApp};
use randroid::{
    text::{Bitmap, Style},
    Access, BluetoothSocket, InputKind, NetworkKind, Pending, PermissionState, Store,
};
use randroid_gles::Gles;
use std::{
    ffi::{c_char, c_int, c_long, c_void},
    ptr,
};

pub(crate) fn input_kind(kind: c_int) -> InputKind {
    match kind {
        1 => InputKind::Password,
        2 => InputKind::Number,
        3 => InputKind::Email,
        _ => InputKind::Text,
    }
}

fn access<T>(result: Access<T>, ready: impl FnOnce(T)) -> c_int {
    match result {
        Access::Ready(value) => {
            ready(value);
            0
        }
        Access::Asking => 1,
        Access::Denied => 2,
        Access::Unavailable => 3,
    }
}

unsafe fn free<T: ?Sized>(pointer: *mut T) {
    if !pointer.is_null() {
        drop(Box::from_raw(pointer));
    }
}

#[repr(C)]
pub struct RdMetrics {
    pub(crate) density: f32,
    pub(crate) insets: [c_int; 4],
    dark: bool,
    rtl: bool,
}

#[no_mangle]
pub unsafe extern "C" fn rd_get_metrics(app: *mut RdApp, out: *mut RdMetrics) {
    let m = (*app).app.metrics();
    let i = m.insets;
    out.write(RdMetrics { density: m.density, insets: [i.left, i.top, i.right, i.bottom], dark: m.dark, rtl: m.rtl });
}

#[no_mangle]
pub unsafe extern "C" fn rd_set_light_system_bars(app: *mut RdApp, light: bool) {
    (*app).app.set_light_system_bars(light);
}

#[no_mangle]
pub unsafe extern "C" fn rd_capture_back(app: *mut RdApp, capture: bool) {
    (*app).app.capture_back(capture);
}

#[no_mangle]
pub unsafe extern "C" fn rd_use_motion_sensors(app: *mut RdApp, on: bool) {
    (*app).app.use_motion_sensors(on);
}

unsafe fn reading(value: Option<[f32; 3]>, out: *mut [f32; 3]) -> bool {
    value.map(|v| out.write(v)).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn rd_acceleration(app: *mut RdApp, out: *mut [f32; 3]) -> bool {
    reading((*app).app.acceleration(), out)
}

#[no_mangle]
pub unsafe extern "C" fn rd_rotation_rate(app: *mut RdApp, out: *mut [f32; 3]) -> bool {
    reading((*app).app.rotation_rate(), out)
}

#[no_mangle]
pub unsafe extern "C" fn rd_start_text_input(app: *mut RdApp, value: *const c_char, cursor: usize, kind: c_int) {
    let value = text(value);
    (*app).app.start_text_input(&value, floor(&value, cursor), input_kind(kind));
}

/// The nearest character boundary at or before `index`.
fn floor(value: &str, index: usize) -> usize {
    (0..=index.min(value.len())).rev().find(|&i| value.is_char_boundary(i)).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn rd_set_input_text(app: *mut RdApp, value: *const c_char) {
    (*app).app.set_input_text(&text(value));
}

#[no_mangle]
pub unsafe extern "C" fn rd_set_input_cursor(app: *mut RdApp, value: *const c_char, cursor: usize) {
    let value = text(value);
    (*app).app.set_input_cursor(&value, floor(&value, cursor));
}

#[no_mangle]
pub unsafe extern "C" fn rd_text_input(
    app: *mut RdApp,
    buffer: *mut u8,
    size: usize,
    cursor: *mut usize,
    submitted: *mut bool,
) -> c_long {
    let Some(input) = (*app).app.text_input() else { return -1 };
    if !cursor.is_null() {
        cursor.write(input.cursor);
    }
    if !submitted.is_null() {
        submitted.write(input.submitted);
    }
    string_out(&input.text, buffer, size)
}

#[no_mangle]
pub unsafe extern "C" fn rd_stop_text_input(app: *mut RdApp) {
    (*app).app.stop_text_input();
}

fn style(size: u32, width: u32, rtl: bool) -> Style {
    Style { size, width: (width > 0).then_some(width), rtl }
}

#[no_mangle]
pub unsafe extern "C" fn rd_text_size(
    app: *mut RdApp,
    value: *const c_char,
    size: u32,
    width: u32,
    rtl: bool,
    out_width: *mut u32,
    out_height: *mut u32,
) {
    let (w, h) = (*app).app.text_size(&text(value), style(size, width, rtl));
    out_width.write(w);
    out_height.write(h);
}

#[repr(C)]
pub struct RdBitmap {
    width: usize,
    height: usize,
    rgba: *mut u8,
}

unsafe fn bitmap_out(bitmap: Option<Bitmap>, out: *mut RdBitmap) -> bool {
    bitmap
        .map(|b| {
            let rgba = Box::into_raw(b.rgba.into_boxed_slice()).cast();
            out.write(RdBitmap { width: b.width, height: b.height, rgba });
        })
        .is_some()
}

#[no_mangle]
pub unsafe extern "C" fn rd_render_text(
    app: *mut RdApp,
    value: *const c_char,
    size: u32,
    width: u32,
    rtl: bool,
    color: u32,
    out: *mut RdBitmap,
) -> bool {
    // Android wants ARGB; C hands over ABGR.
    let [r, g, b, a] = color.to_le_bytes();
    let argb = u32::from_be_bytes([a, r, g, b]);
    bitmap_out((*app).app.render_text(&text(value), style(size, width, rtl), argb), out)
}

#[no_mangle]
pub unsafe extern "C" fn rd_decode_image(app: *mut RdApp, data: *const u8, length: usize, out: *mut RdBitmap) -> bool {
    bitmap_out((*app).app.decode_image(bytes(data, length)), out)
}

#[no_mangle]
pub unsafe extern "C" fn rd_bitmap_free(bitmap: *mut RdBitmap) {
    let b = &mut *bitmap;
    if !b.rgba.is_null() {
        free(ptr::slice_from_raw_parts_mut(b.rgba, b.width * b.height * 4));
        b.rgba = ptr::null_mut();
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_caret_x(app: *mut RdApp, value: *const c_char, size: u32, index: usize) -> f32 {
    let value = text(value);
    (*app).app.caret_x(&value, size, floor(&value, index))
}

#[no_mangle]
pub unsafe extern "C" fn rd_index_at(app: *mut RdApp, value: *const c_char, size: u32, x: f32) -> usize {
    (*app).app.index_at(&text(value), size, x)
}

#[no_mangle]
pub extern "C" fn rd_gl_new() -> *mut Gles {
    match Gles::new() {
        Ok(gl) => Box::into_raw(Box::new(gl)),
        Err(error) => {
            randroid::log(&error);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_gl_free(gl: *mut Gles) {
    free(gl);
}

#[no_mangle]
pub unsafe extern "C" fn rd_gl_frame(
    gl: *mut Gles,
    app: *mut RdApp,
    paint: unsafe extern "C" fn(c_int, c_int, *mut c_void),
    user: *mut c_void,
) -> bool {
    (*gl).frame((*app).app, |_, width, height| paint(width, height, user))
}

#[link(name = "EGL")]
extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> *mut c_void;
}

#[no_mangle]
pub unsafe extern "C" fn rd_gl_proc(name: *const c_char) -> *mut c_void {
    eglGetProcAddress(name)
}

#[no_mangle]
pub unsafe extern "C" fn rd_with_window(
    app: *mut RdApp,
    used: unsafe extern "C" fn(*mut c_void, c_int, c_int, *mut c_void),
    user: *mut c_void,
) -> bool {
    (*app).app.with_window(|window, _| used(window.as_ptr(), window.width(), window.height(), user)).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn rd_permission(app: *mut RdApp, name: *const c_char) -> c_int {
    match (*app).app.permission(&text(name)) {
        PermissionState::Granted => 0,
        PermissionState::NotAsked => 1,
        PermissionState::Pending => 2,
        PermissionState::Denied => 3,
    }
}

#[repr(C)]
pub struct RdLocation {
    latitude: f64,
    longitude: f64,
    accuracy_metres: f32,
    age_seconds: u64,
}

#[no_mangle]
pub unsafe extern "C" fn rd_location(app: *mut RdApp, out: *mut RdLocation) -> c_int {
    access((*app).app.location(), |l| {
        out.write(RdLocation {
            latitude: l.latitude,
            longitude: l.longitude,
            accuracy_metres: l.accuracy_metres,
            age_seconds: l.age_seconds,
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn rd_notify(app: *mut RdApp, title: *const c_char, body: *const c_char) -> c_int {
    access((*app).app.notify(&text(title), &text(body)), |()| {})
}

#[repr(C)]
pub struct RdNetwork {
    kind: c_int,
    internet: bool,
    metered: bool,
    vpn: bool,
}

#[no_mangle]
pub unsafe extern "C" fn rd_network(app: *mut RdApp, out: *mut RdNetwork) -> c_int {
    access((*app).app.network(), |n| {
        let kind = match n.kind {
            NetworkKind::Offline => 0,
            NetworkKind::Wifi => 1,
            NetworkKind::Cellular => 2,
            NetworkKind::Ethernet => 3,
            NetworkKind::Other => 4,
        };
        out.write(RdNetwork { kind, internet: n.internet, metered: n.metered, vpn: n.vpn });
    })
}

#[repr(C)]
pub struct RdDevice {
    name: [u8; 248],
    address: [u8; 18],
}

#[no_mangle]
pub unsafe extern "C" fn rd_bluetooth_devices(app: *mut RdApp, out: *mut RdDevice, max: usize, count: *mut usize) -> c_int {
    count.write(0);
    access((*app).app.bluetooth_devices(), |devices| {
        for (i, d) in devices.iter().take(max).enumerate() {
            let slot = out.add(i);
            string_out(&d.name, ptr::addr_of_mut!((*slot).name).cast(), 248);
            string_out(&d.address, ptr::addr_of_mut!((*slot).address).cast(), 18);
            count.write(i + 1);
        }
    })
}

pub struct RdBluetooth {
    pending: Pending<Result<BluetoothSocket, String>>,
    /// Set once, by the first poll that finds an answer.
    socket: std::sync::OnceLock<Option<BluetoothSocket>>,
}

impl RdBluetooth {
    fn socket(&self) -> Option<&BluetoothSocket> {
        self.socket.get()?.as_ref()
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_bluetooth_connect(app: *mut RdApp, address: *const c_char) -> *mut RdBluetooth {
    let pending = (*app).app.bluetooth_connect(&text(address));
    Box::into_raw(Box::new(RdBluetooth { pending, socket: Default::default() }))
}

#[no_mangle]
pub unsafe extern "C" fn rd_bluetooth_poll(link: *mut RdBluetooth) -> c_int {
    let link = &*link;
    if let Some(result) = link.pending.take() {
        if let Err(error) = &result {
            randroid::log(error);
        }
        let _ = link.socket.set(result.ok());
    }
    match link.socket.get() {
        None => 0,
        Some(Some(_)) => 1,
        Some(None) => 2,
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_bluetooth_write(link: *mut RdBluetooth, data: *const u8, length: usize) -> bool {
    (*link).socket().is_some_and(|s| s.write(bytes(data, length)).is_ok())
}

/// What did not fit the caller's buffer is dropped, so make it 4 KiB or more.
#[no_mangle]
pub unsafe extern "C" fn rd_bluetooth_read(link: *mut RdBluetooth, buffer: *mut u8, size: usize) -> c_long {
    match (*link).socket().map(BluetoothSocket::read) {
        Some(Ok(data)) => copy_out(&data, buffer, size).min(size as c_long),
        _ => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_bluetooth_close(link: *mut RdBluetooth) {
    if let Some(socket) = (*link).socket() {
        socket.close();
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_bluetooth_free(link: *mut RdBluetooth) {
    free(link);
}

#[no_mangle]
pub unsafe extern "C" fn rd_spawn(app: *mut RdApp, work: unsafe extern "C" fn(*mut c_void), user: *mut c_void) -> *mut Pending<()> {
    // The C side is responsible for what `user` points at.
    let user = user as usize;
    Box::into_raw(Box::new((*app).app.spawn(move || unsafe { work(user as *mut c_void) })))
}

#[no_mangle]
pub unsafe extern "C" fn rd_task_done(task: *const Pending<()>) -> bool {
    (*task).is_done()
}

#[no_mangle]
pub unsafe extern "C" fn rd_task_free(task: *mut Pending<()>) {
    free(task);
}

unsafe fn path_out(path: std::path::PathBuf, buffer: *mut u8, size: usize) -> c_long {
    string_out(&path.to_string_lossy(), buffer, size)
}

#[no_mangle]
pub unsafe extern "C" fn rd_data_dir(app: *mut RdApp, buffer: *mut u8, size: usize) -> c_long {
    path_out((*app).app.data_dir(), buffer, size)
}

#[no_mangle]
pub unsafe extern "C" fn rd_cache_dir(app: *mut RdApp, buffer: *mut u8, size: usize) -> c_long {
    path_out((*app).app.cache_dir(), buffer, size)
}

#[no_mangle]
pub unsafe extern "C" fn rd_store_open(app: *mut RdApp, name: *const c_char) -> *mut Store {
    Box::into_raw(Box::new((*app).app.store(&text(name))))
}

#[no_mangle]
pub unsafe extern "C" fn rd_store_get(store: *const Store, key: *const c_char, buffer: *mut u8, size: usize) -> c_long {
    (*store).get(&text(key)).map_or(-1, |v| string_out(v, buffer, size))
}

#[no_mangle]
pub unsafe extern "C" fn rd_store_set(store: *mut Store, key: *const c_char, value: *const c_char) -> bool {
    (*store).set(&text(key), text(value))
}

#[no_mangle]
pub unsafe extern "C" fn rd_store_remove(store: *mut Store, key: *const c_char) -> bool {
    (*store).remove(&text(key))
}

#[no_mangle]
pub unsafe extern "C" fn rd_store_free(store: *mut Store) {
    free(store);
}

