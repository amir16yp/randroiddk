//! The GUI.

use super::{bytes, system::input_kind, text, to_c, RdEvent};
use randroid_ui::{Color, Image, Motion, Transition, Ui};
use std::ffi::{c_char, c_int, c_void};

type Content = unsafe extern "C" fn(*mut c_void, *mut c_void);
type Item = unsafe extern "C" fn(*mut c_void, usize, *mut c_void);

unsafe fn ui<'a>(pointer: *mut c_void) -> &'a mut Ui<'a> {
    &mut *pointer.cast()
}

fn handle(ui: &mut Ui) -> *mut c_void {
    std::ptr::from_mut(ui).cast()
}

fn color(c: u32) -> Color {
    let [r, g, b, a] = c.to_le_bytes();
    Color::rgba(r, g, b, f32::from(a) / 255.0)
}

fn packed(c: Color) -> u32 {
    u32::from_le_bytes(c.0.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
}

unsafe fn strings(names: *const *const c_char, count: usize) -> Vec<String> {
    (0..count).map(|i| text(*names.add(i)).into_owned()).collect()
}

#[no_mangle]
pub extern "C" fn rd_hsla(hue: f32, saturation: f32, lightness: f32, alpha: f32) -> u32 {
    packed(Color::hsla(hue, saturation, lightness, alpha))
}

#[no_mangle]
pub unsafe extern "C" fn rd_run_ui(app: *mut super::RdApp, build: Content, user: *mut c_void) {
    randroid_ui::run((*app).app, |u| build(handle(u), user));
}

macro_rules! plain {
    ($($name:ident => $method:ident),*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $name(u: *mut c_void) {
            ui(u).$method();
        }
    )*};
}
plain!(rd_open_drawer => open_drawer, rd_close_drawer => close_drawer, rd_stick_to_bottom => stick_to_bottom,
    rd_divider => divider, rd_spinner => spinner);

macro_rules! texts {
    ($($name:ident => $method:ident),*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $name(u: *mut c_void, value: *const c_char) {
            ui(u).$method(&text(value));
        }
    )*};
}
texts!(rd_top_bar => top_bar, rd_title => title, rd_heading => heading, rd_label => label, rd_toast => toast);

macro_rules! buttons {
    ($($name:ident => $method:ident($($arg:ident: $type:ty => $pass:expr),*)),*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $name(u: *mut c_void, label: *const c_char, $($arg: $type),*) -> bool {
            ui(u).$method(&text(label), $($pass),*)
        }
    )*};
}
buttons!(
    rd_button => button(),
    rd_button_secondary => button_secondary(),
    rd_list_item => list_item(selected: bool => selected),
    rd_toggle => toggle(on: *mut bool => &mut *on),
    rd_checkbox => checkbox(on: *mut bool => &mut *on),
    rd_radio => radio(selected: *mut usize => &mut *selected, value: usize => value)
);

#[no_mangle]
pub unsafe extern "C" fn rd_stepper(u: *mut c_void, label: *const c_char, value: *mut c_int, min: c_int, max: c_int) -> bool {
    ui(u).stepper(&text(label), &mut *value, min..=max)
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
pub unsafe extern "C" fn rd_spacer(u: *mut c_void, height: f32) {
    ui(u).spacer(height);
}

#[no_mangle]
pub unsafe extern "C" fn rd_skeleton(u: *mut c_void, lines: usize) {
    ui(u).skeleton(lines);
}

#[no_mangle]
pub unsafe extern "C" fn rd_badge(u: *mut c_void, label: *const c_char, count: u32) {
    ui(u).badge(&text(label), count);
}

#[no_mangle]
pub unsafe extern "C" fn rd_ui_width(u: *mut c_void) -> f32 {
    ui(u).width()
}

#[no_mangle]
pub unsafe extern "C" fn rd_sidebar(u: *mut c_void, id: *const c_char, width: f32, content: Content, user: *mut c_void) {
    ui(u).sidebar(&text(id), width, |u| content(handle(u), user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_bottom_panel(u: *mut c_void, id: *const c_char, content: Content, user: *mut c_void) {
    ui(u).bottom_panel(&text(id), |u| content(handle(u), user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_card(u: *mut c_void, content: Content, user: *mut c_void) {
    ui(u).card(|u| content(handle(u), user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_grid(u: *mut c_void, min_width: f32, count: usize, item: Item, user: *mut c_void) {
    ui(u).grid(min_width, count, |u, i| item(handle(u), i, user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_columns(u: *mut c_void, widths: *const f32, count: usize, item: Item, user: *mut c_void) {
    if count > 0 {
        let widths = std::slice::from_raw_parts(widths, count);
        ui(u).columns(widths, |u, i| item(handle(u), i, user));
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_expander(u: *mut c_void, label: *const c_char, content: Content, user: *mut c_void) {
    ui(u).expander(&text(label), |u| content(handle(u), user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_dialog(
    u: *mut c_void,
    title: *const c_char,
    open: *mut bool,
    content: unsafe extern "C" fn(*mut c_void, *mut bool, *mut c_void),
    user: *mut c_void,
) {
    ui(u).dialog(&text(title), &mut *open, |u, open| content(handle(u), open, user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_chips(u: *mut c_void, names: *const *const c_char, on: *mut bool, count: usize) -> bool {
    let names = strings(names, count);
    let mut items: Vec<(&str, bool)> = names.iter().enumerate().map(|(i, n)| (n.as_str(), *on.add(i))).collect();
    let changed = ui(u).chips(&mut items);
    for (i, (_, value)) in items.iter().enumerate() {
        on.add(i).write(*value);
    }
    changed
}

#[no_mangle]
pub unsafe extern "C" fn rd_tabs(u: *mut c_void, selected: *mut usize, names: *const *const c_char, count: usize) -> bool {
    let names = strings(names, count);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    ui(u).tabs(&mut *selected, &names)
}

#[no_mangle]
pub unsafe extern "C" fn rd_dropdown(
    u: *mut c_void,
    label: *const c_char,
    selected: *mut usize,
    options: *const *const c_char,
    count: usize,
) -> bool {
    let options = strings(options, count);
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    ui(u).dropdown(&text(label), &mut *selected, &options)
}

#[no_mangle]
pub unsafe extern "C" fn rd_text_field_kind(
    u: *mut c_void,
    id: *const c_char,
    buffer: *mut u8,
    size: usize,
    placeholder: *const c_char,
    kind: c_int,
) -> bool {
    if size == 0 {
        return false;
    }
    let held = std::slice::from_raw_parts_mut(buffer, size);
    let end = held.iter().position(|&b| b == 0).unwrap_or(size - 1);
    let mut value = String::from_utf8_lossy(&held[..end]).into_owned();
    let response = ui(u).text_field_kind(&text(id), &mut value, &text(placeholder), input_kind(kind));
    if response.changed {
        // Cuts on a character boundary if it does not fit.
        super::string_out(&value, buffer, size);
    }
    response.submitted
}

#[no_mangle]
pub unsafe extern "C" fn rd_text_field(
    u: *mut c_void,
    id: *const c_char,
    buffer: *mut u8,
    size: usize,
    placeholder: *const c_char,
) -> bool {
    rd_text_field_kind(u, id, buffer, size, placeholder, 0)
}

#[no_mangle]
pub unsafe extern "C" fn rd_image_from_bytes(data: *const u8, length: usize) -> *mut Image {
    Box::into_raw(Box::new(Image::from_bytes(bytes(data, length))))
}

#[no_mangle]
pub unsafe extern "C" fn rd_image_from_rgba(width: usize, height: usize, pixels: *const u8) -> *mut Image {
    let pixels = bytes(pixels, width * height * 4).to_vec();
    Box::into_raw(Box::new(Image::from_rgba(width, height, pixels)))
}

#[no_mangle]
pub unsafe extern "C" fn rd_image_free(image: *mut Image) {
    if !image.is_null() {
        drop(Box::from_raw(image));
    }
}

#[no_mangle]
pub unsafe extern "C" fn rd_show_image(u: *mut c_void, image: *const Image) {
    ui(u).image(&*image);
}

#[no_mangle]
pub unsafe extern "C" fn rd_avatar(
    u: *mut c_void,
    name: *const c_char,
    tint: u32,
    picture: *const Image,
    selected: bool,
) -> bool {
    ui(u).avatar(&text(name), color(tint), picture.as_ref(), selected)
}

#[no_mangle]
pub unsafe extern "C" fn rd_message(
    u: *mut c_void,
    sender: *const c_char,
    tint: u32,
    picture: *const Image,
    body: *const c_char,
) {
    ui(u).message(&text(sender), color(tint), picture.as_ref(), &text(body));
}

const MOTIONS: [Motion; 5] = [Motion::Off, Motion::Smooth, Motion::Snappy, Motion::Bouncy, Motion::Gentle];

#[no_mangle]
pub unsafe extern "C" fn rd_set_motion(u: *mut c_void, motion: c_int) {
    ui(u).set_motion(usize::try_from(motion).ok().and_then(|i| MOTIONS.get(i).copied()).unwrap_or_default());
}

#[no_mangle]
pub unsafe extern "C" fn rd_get_motion(u: *mut c_void) -> c_int {
    let now = ui(u).motion();
    MOTIONS.iter().position(|&m| m == now).unwrap_or(0) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn rd_animate(u: *mut c_void, id: *const c_char, target: f32) -> f32 {
    ui(u).animate(&text(id), target)
}

#[no_mangle]
pub unsafe extern "C" fn rd_appear(u: *mut c_void, id: *const c_char, transition: c_int, content: Content, user: *mut c_void) {
    let transition = match transition {
        1 => Transition::SlideUp,
        2 => Transition::SlideDown,
        3 => Transition::SlideSide,
        _ => Transition::Fade,
    };
    ui(u).appear(&text(id), transition, |u| content(handle(u), user));
}

#[no_mangle]
pub unsafe extern "C" fn rd_ui_event(u: *mut c_void, index: usize, out: *mut RdEvent) -> bool {
    ui(u).events().get(index).map(|&e| out.write(to_c(e))).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn rd_is_dark(u: *mut c_void) -> bool {
    ui(u).is_dark()
}

#[no_mangle]
pub unsafe extern "C" fn rd_set_dark(u: *mut c_void, dark: bool) {
    ui(u).set_dark(dark);
}

#[no_mangle]
pub unsafe extern "C" fn rd_is_rtl(u: *mut c_void) -> bool {
    ui(u).is_rtl()
}

#[no_mangle]
pub unsafe extern "C" fn rd_set_rtl(u: *mut c_void, rtl: bool) {
    ui(u).set_rtl(rtl);
}

#[no_mangle]
pub unsafe extern "C" fn rd_get_theme(u: *mut c_void, out: *mut [u32; 9]) {
    let t = ui(u).theme;
    let all = [t.background, t.surface, t.outline, t.text, t.muted, t.accent, t.on_accent, t.track, t.shadow];
    out.write(all.map(packed));
}

#[no_mangle]
pub unsafe extern "C" fn rd_set_theme(u: *mut c_void, colors: *const [u32; 9]) {
    let [background, surface, outline, text, muted, accent, on_accent, track, shadow] = (*colors).map(color);
    let t = &mut ui(u).theme;
    (t.background, t.surface, t.outline, t.text) = (background, surface, outline, text);
    (t.muted, t.accent, t.on_accent, t.track, t.shadow) = (muted, accent, on_accent, track, shadow);
}
