//! On-screen game controls.

use super::{system::RdMetrics, text, touches, RdEvent};
use randroid::{Control, Corner, Frame, Insets, Place, TouchControls};
use randroid_ui::Ui;
use std::ffi::{c_char, c_int, c_void};

fn place(corner: c_int, x: f32, y: f32, radius: f32) -> Place {
    let corner = match corner {
        0 => Corner::TopLeft,
        1 => Corner::TopRight,
        2 => Corner::BottomLeft,
        _ => Corner::BottomRight,
    };
    Place::new(corner, x, y, radius)
}

fn control(id: c_int) -> Control {
    Control(usize::try_from(id).unwrap_or(usize::MAX))
}

#[no_mangle]
pub extern "C" fn rd_controls_new() -> *mut TouchControls {
    Box::into_raw(Box::default())
}

#[no_mangle]
pub unsafe extern "C" fn rd_controls_free(controls: *mut TouchControls) {
    if !controls.is_null() {
        drop(Box::from_raw(controls));
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_add_stick(
    controls: *mut TouchControls,
    corner: c_int,
    x: f32,
    y: f32,
    radius: f32,
    floating: bool,
) -> c_int {
    let at = place(corner, x, y, radius);
    let added = if floating { (*controls).floating_stick(at) } else { (*controls).stick(at) };
    added.0 as c_int
}

#[no_mangle]
pub unsafe extern "C" fn rd_add_dpad(controls: *mut TouchControls, corner: c_int, x: f32, y: f32, radius: f32) -> c_int {
    (*controls).dpad(place(corner, x, y, radius)).0 as c_int
}

#[no_mangle]
pub unsafe extern "C" fn rd_add_button(
    controls: *mut TouchControls,
    corner: c_int,
    x: f32,
    y: f32,
    radius: f32,
    label: *const c_char,
) -> c_int {
    (*controls).button(place(corner, x, y, radius), &text(label)).0 as c_int
}

#[no_mangle]
pub unsafe extern "C" fn rd_controls_update(
    controls: *mut TouchControls,
    events: *const RdEvent,
    count: usize,
    width: c_int,
    height: c_int,
    metrics: *const RdMetrics,
) {
    let [left, top, right, bottom] = (*metrics).insets;
    let insets = Insets { left, top, right, bottom };
    (*controls).update(&touches(events, count), (width as f32, height as f32), (*metrics).density, insets);
}

#[no_mangle]
pub unsafe extern "C" fn rd_control_value(controls: *const TouchControls, id: c_int, x: *mut f32, y: *mut f32) {
    (*x, *y) = (*controls).value(control(id));
}

macro_rules! states {
    ($($name:ident => $method:ident),*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $name(controls: *const TouchControls, id: c_int) -> bool {
            (*controls).$method(control(id))
        }
    )*};
}
states!(rd_control_held => held, rd_control_pressed => pressed, rd_control_released => released);

#[no_mangle]
pub unsafe extern "C" fn rd_controls_reset(controls: *mut TouchControls) {
    (*controls).reset();
}

#[repr(C)]
pub struct RdShape {
    x: f32,
    y: f32,
    radius: f32,
    solid: bool,
    active: bool,
    label: [u8; 16],
}

#[no_mangle]
pub unsafe extern "C" fn rd_controls_shapes(controls: *const TouchControls, out: *mut RdShape, max: usize) -> usize {
    let shapes = (*controls).shapes();
    for (i, s) in shapes.iter().take(max).enumerate() {
        let shape = RdShape { x: s.x, y: s.y, radius: s.radius, solid: s.solid, active: s.active, label: [0; 16] };
        out.add(i).write(shape);
        super::string_out(s.label, std::ptr::addr_of_mut!((*out.add(i)).label).cast(), 16);
    }
    shapes.len()
}

#[no_mangle]
pub unsafe extern "C" fn rd_controls_paint(controls: *const TouchControls, frame: *mut Frame, color: u32) {
    (*controls).paint(&mut *frame, color);
}

#[no_mangle]
pub unsafe extern "C" fn rd_ui_controls(ui: *mut c_void, controls: *mut TouchControls) {
    (*ui.cast::<Ui>()).touch_controls(&mut *controls);
}
