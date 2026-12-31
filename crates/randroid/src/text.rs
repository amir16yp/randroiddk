//! Text and images through Android's own engine, so every script, right to left
//! writing and colour emoji work exactly as they do elsewhere on the phone.
//! Sizes here are in pixels. Use it from the app thread.

use crate::{byte_index, utf16_index, App};
use jni::{
    errors::Result,
    objects::{JIntArray, JObject, JValue},
    JNIEnv,
};

/// Straight (not premultiplied) RGBA.
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    /// Font size.
    pub size: u32,
    /// Wrap width; `None` keeps the text on one line.
    pub width: Option<u32>,
    /// Align left-to-right paragraphs to the right, for mirrored layouts.
    pub rtl: bool,
}

const LAYOUT: &str = "android/text/StaticLayout";

fn paint<'a>(env: &mut JNIEnv<'a>, size: u32, argb: u32) -> Result<JObject<'a>> {
    // ANTI_ALIAS_FLAG | SUBPIXEL_TEXT_FLAG
    let paint = env.new_object("android/text/TextPaint", "(I)V", &[JValue::Int(0x81)])?;
    env.call_method(&paint, "setTextSize", "(F)V", &[JValue::Float(size as f32)])?;
    env.call_method(&paint, "setColor", "(I)V", &[JValue::Int(argb as i32)])?;
    Ok(paint)
}

fn layout<'a>(env: &mut JNIEnv<'a>, text: &str, style: Style, argb: u32) -> Result<JObject<'a>> {
    let string = env.new_string(text)?;
    let paint = paint(env, style.size, argb)?;
    let width = match style.width {
        Some(width) => width.max(1) as i32,
        None => {
            let desired = env.call_static_method(
                "android/text/Layout",
                "getDesiredWidth",
                "(Ljava/lang/CharSequence;Landroid/text/TextPaint;)F",
                &[JValue::Object(&string), JValue::Object(&paint)],
            )?;
            (desired.f()?.ceil() as i32).max(1)
        }
    };
    let first = build(env, &string, &paint, text, width, None)?;
    let left_to_right = env.call_method(&first, "getParagraphDirection", "(I)I", &[JValue::Int(0)])?.i()? == 1;
    if !(style.rtl && left_to_right && style.width.is_some()) {
        return Ok(first);
    }
    let opposite = env
        .get_static_field("android/text/Layout$Alignment", "ALIGN_OPPOSITE", "Landroid/text/Layout$Alignment;")?
        .l()?;
    build(env, &string, &paint, text, width, Some(&opposite))
}

/// One builder per layout: `build` recycles it.
fn build<'a>(
    env: &mut JNIEnv<'a>,
    string: &JObject,
    paint: &JObject,
    text: &str,
    width: i32,
    alignment: Option<&JObject>,
) -> Result<JObject<'a>> {
    let builder = env
        .call_static_method(
            "android/text/StaticLayout$Builder",
            "obtain",
            "(Ljava/lang/CharSequence;IILandroid/text/TextPaint;I)Landroid/text/StaticLayout$Builder;",
            &[
                JValue::Object(string),
                JValue::Int(0),
                JValue::Int(utf16_index(text, text.len()) as i32),
                JValue::Object(paint),
                JValue::Int(width),
            ],
        )?
        .l()?;
    if let Some(alignment) = alignment {
        env.call_method(
            &builder,
            "setAlignment",
            "(Landroid/text/Layout$Alignment;)Landroid/text/StaticLayout$Builder;",
            &[JValue::Object(alignment)],
        )?;
    }
    env.call_method(&builder, "build", format!("()L{LAYOUT};"), &[])?.l()
}

fn size_of(env: &mut JNIEnv, layout: &JObject) -> Result<(i32, i32)> {
    let width = env.call_method(layout, "getWidth", "()I", &[])?.i()?;
    let height = env.call_method(layout, "getHeight", "()I", &[])?.i()?;
    Ok((width, height))
}

fn pixels(env: &mut JNIEnv, bitmap: &JObject, width: i32, height: i32) -> Result<Bitmap> {
    let array: JIntArray = env.new_int_array(width * height)?;
    env.call_method(
        bitmap,
        "getPixels",
        "([IIIIIII)V",
        &[
            JValue::Object(&array),
            JValue::Int(0),
            JValue::Int(width),
            JValue::Int(0),
            JValue::Int(0),
            JValue::Int(width),
            JValue::Int(height),
        ],
    )?;
    let mut argb = vec![0i32; (width * height) as usize];
    env.get_int_array_region(&array, 0, &mut argb)?;
    env.call_method(bitmap, "recycle", "()V", &[])?;
    let rgba = argb.iter().flat_map(|&p| {
        let [a, r, g, b] = (p as u32).to_be_bytes();
        [r, g, b, a]
    });
    Ok(Bitmap { width: width as usize, height: height as usize, rgba: rgba.collect() })
}

impl App {
    /// The width and height the text occupies.
    pub fn text_size(&self, text: &str, style: Style) -> (u32, u32) {
        self.java()
            .with(|env, _| {
                let layout = layout(env, text, style, 0)?;
                size_of(env, &layout)
            })
            .map_or((0, 0), |(w, h)| (w as u32, h as u32))
    }

    /// Draws text into a transparent bitmap. `argb` is the text colour.
    pub fn render_text(&self, text: &str, style: Style, argb: u32) -> Option<Bitmap> {
        self.java().with(|env, _| {
            let layout = layout(env, text, style, argb)?;
            let (width, height) = size_of(env, &layout)?;
            // Stay within what a GPU texture can hold.
            let (width, height) = (width.clamp(1, 4096), height.clamp(1, 4096));
            let config = env
                .get_static_field("android/graphics/Bitmap$Config", "ARGB_8888", "Landroid/graphics/Bitmap$Config;")?
                .l()?;
            let bitmap = env
                .call_static_method(
                    "android/graphics/Bitmap",
                    "createBitmap",
                    "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
                    &[JValue::Int(width), JValue::Int(height), JValue::Object(&config)],
                )?
                .l()?;
            let canvas = env.new_object("android/graphics/Canvas", "(Landroid/graphics/Bitmap;)V", &[JValue::Object(&bitmap)])?;
            env.call_method(&layout, "draw", "(Landroid/graphics/Canvas;)V", &[JValue::Object(&canvas)])?;
            pixels(env, &bitmap, width, height)
        })
    }

    /// Horizontal position of the cursor at byte `index` of a single line.
    pub fn caret_x(&self, text: &str, size: u32, index: usize) -> f32 {
        let style = Style { size, width: None, rtl: false };
        self.java()
            .with(|env, _| {
                let layout = layout(env, text, style, 0)?;
                let index = JValue::Int(utf16_index(text, index) as i32);
                env.call_method(&layout, "getPrimaryHorizontal", "(I)F", &[index])?.f()
            })
            .unwrap_or(0.0)
    }

    /// The byte index nearest to `x` in a single line.
    pub fn index_at(&self, text: &str, size: u32, x: f32) -> usize {
        let style = Style { size, width: None, rtl: false };
        self.java()
            .with(|env, _| {
                let layout = layout(env, text, style, 0)?;
                let args = [JValue::Int(0), JValue::Float(x)];
                env.call_method(&layout, "getOffsetForHorizontal", "(IF)I", &args)?.i()
            })
            .map_or(text.len(), |units| byte_index(text, units.max(0) as usize))
    }

    /// Decodes PNG, JPEG, WebP and whatever else Android understands, scaled
    /// down if either side exceeds 2048 pixels.
    pub fn decode_image(&self, data: &[u8]) -> Option<Bitmap> {
        self.java().with(|env, _| {
            let array = env.byte_array_from_slice(data)?;
            let mut bitmap = env
                .call_static_method(
                    "android/graphics/BitmapFactory",
                    "decodeByteArray",
                    "([BII)Landroid/graphics/Bitmap;",
                    &[JValue::Object(&array), JValue::Int(0), JValue::Int(data.len() as i32)],
                )?
                .l()?;
            let mut width = env.call_method(&bitmap, "getWidth", "()I", &[])?.i()?;
            let mut height = env.call_method(&bitmap, "getHeight", "()I", &[])?.i()?;
            let largest = width.max(height);
            if largest > 2048 {
                (width, height) = ((width * 2048 / largest).max(1), (height * 2048 / largest).max(1));
                bitmap = env
                    .call_static_method(
                        "android/graphics/Bitmap",
                        "createScaledBitmap",
                        "(Landroid/graphics/Bitmap;IIZ)Landroid/graphics/Bitmap;",
                        &[JValue::Object(&bitmap), JValue::Int(width), JValue::Int(height), JValue::Bool(1)],
                    )?
                    .l()?;
            }
            pixels(env, &bitmap, width, height)
        })
    }
}
