//! Draws the frame with OpenGL ES. Text and images come from Android itself.

use crate::image::Source;
use crate::{Color, Draw, Image, Input, InputRequest, Platform, Ui, UiState};
use randroid::{
    text::{Bitmap, Style},
    App,
};
use randroid_gles::{glow, glow::HasContext, Gles};
use std::{cell::RefCell, collections::HashMap};

/// position, local, size, color, radius, blur, mode, uv
const FLOATS: usize = 15;
/// Textures unused for this many frames are freed.
const KEEP: u64 = 120;

struct System<'a> {
    app: &'a App,
    density: f32,
    sizes: &'a RefCell<HashMap<(String, Style), (u32, u32)>>,
    images: &'a RefCell<HashMap<u64, (f32, f32)>>,
}

impl System<'_> {
    fn px(&self, size: f32) -> u32 {
        (size * self.density).round() as u32
    }

    fn measure(&self, text: &str, style: Style) -> (u32, u32) {
        let mut sizes = self.sizes.borrow_mut();
        if sizes.len() > 2000 {
            sizes.clear();
        }
        *sizes.entry((text.to_owned(), style)).or_insert_with(|| self.app.text_size(text, style))
    }
}

impl Platform for System<'_> {
    fn text_size(&self, text: &str, size: f32, width: Option<f32>) -> (f32, f32) {
        let style = Style { size: self.px(size), width: width.map(|w| self.px(w)), rtl: false };
        let (w, h) = self.measure(text, style);
        (w as f32 / self.density, h as f32 / self.density)
    }

    fn caret_x(&self, text: &str, size: f32, index: usize) -> f32 {
        self.app.caret_x(text, self.px(size), index) / self.density
    }

    fn index_at(&self, text: &str, size: f32, x: f32) -> usize {
        self.app.index_at(text, self.px(size), x * self.density)
    }

    fn image_size(&self, image: &Image) -> (f32, f32) {
        *self.images.borrow_mut().entry(image.id()).or_insert_with(|| match image.source() {
            Source::Rgba { width, height, .. } => (*width as f32, *height as f32),
            Source::Encoded(data) => {
                self.app.decode_image(data).map_or((0.0, 0.0), |b| (b.width as f32, b.height as f32))
            }
        })
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Text(String, Style, u32),
    Image(u64),
}

#[derive(Clone, Copy)]
struct Texture {
    handle: glow::Texture,
    width: f32,
    height: f32,
    used: u64,
}

fn argb(color: Color) -> u32 {
    let [r, g, b, a] = color.0.map(|v| (v * 255.0).round() as u8);
    u32::from_be_bytes([a, r, g, b])
}

const VERTEX: &str = "#version 300 es
layout(location = 0) in vec2 position;
layout(location = 1) in vec2 local;
layout(location = 2) in vec2 size;
layout(location = 3) in vec4 color;
layout(location = 4) in vec3 style; // radius, blur, mode
layout(location = 5) in vec2 uv;
uniform vec2 screen;
out vec2 v_local;
out vec2 v_size;
out vec4 v_color;
out vec3 v_style;
out vec2 v_uv;
void main() {
    gl_Position = vec4(position.x / screen.x * 2.0 - 1.0, 1.0 - position.y / screen.y * 2.0, 0.0, 1.0);
    v_local = local;
    v_size = size;
    v_color = color;
    v_style = style;
    v_uv = uv;
}";

const FRAGMENT: &str = "#version 300 es
precision highp float;
in vec2 v_local;
in vec2 v_size;
in vec4 v_color;
in vec3 v_style;
in vec2 v_uv;
uniform sampler2D picture;
out vec4 result;
void main() {
    // Signed distance to a rounded box gives smooth edges and soft shadows.
    vec2 q = abs(v_local) - v_size * 0.5 + v_style.x;
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - v_style.x;
    float soft = max(v_style.y, 0.75);
    float alpha = 1.0 - smoothstep(-soft, soft, d);
    vec4 color = v_color;
    if (v_style.z > 0.5) {
        color *= texture(picture, v_uv);
        // Only rounded pictures need the mask; text must not be trimmed.
        if (v_style.x < 0.5) alpha = 1.0;
    }
    result = vec4(color.rgb, color.a * alpha);
}";

struct Renderer {
    program: glow::Program,
    array: glow::VertexArray,
    buffer: glow::Buffer,
    screen: Option<glow::UniformLocation>,
    textures: HashMap<Key, Texture>,
    frame: u64,
    vertices: Vec<f32>,
}

impl Renderer {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let program = gl.create_program()?;
        for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }

        let array = gl.create_vertex_array()?;
        let buffer = gl.create_buffer()?;
        gl.bind_vertex_array(Some(array));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
        let mut offset = 0;
        for (i, count) in [2, 2, 2, 4, 3, 2].into_iter().enumerate() {
            gl.enable_vertex_attrib_array(i as u32);
            gl.vertex_attrib_pointer_f32(i as u32, count, glow::FLOAT, false, (FLOATS * 4) as i32, offset);
            offset += count * 4;
        }
        Ok(Self {
            screen: gl.get_uniform_location(program, "screen"),
            program,
            array,
            buffer,
            textures: HashMap::new(),
            frame: 0,
            vertices: Vec::new(),
        })
    }

    /// Returns the texture for `key`, making and uploading it on first use.
    unsafe fn texture(&mut self, gl: &glow::Context, key: Key, make: impl FnOnce() -> Option<Bitmap>) -> Option<Texture> {
        if let Some(texture) = self.textures.get_mut(&key) {
            texture.used = self.frame;
            return Some(*texture);
        }
        let bitmap = make()?;
        let handle = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(handle));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            bitmap.width as i32,
            bitmap.height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&bitmap.rgba)),
        );
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        let texture = Texture { handle, width: bitmap.width as f32, height: bitmap.height as f32, used: self.frame };
        self.textures.insert(key, texture);
        Some(texture)
    }

    /// `rect` is x, y, w, h in pixels, grown by `pad` on each side.
    fn quad(&mut self, rect: [f32; 4], pad: f32, color: Color, style: [f32; 3]) {
        let [x, y, w, h] = rect;
        for (i, j) in [(0, 0), (1, 0), (0, 1), (0, 1), (1, 0), (1, 1)] {
            let (i, j) = (i as f32, j as f32);
            self.vertices.extend([x - pad + (w + 2.0 * pad) * i, y - pad + (h + 2.0 * pad) * j]);
            self.vertices.extend([(i - 0.5) * (w + 2.0 * pad), (j - 0.5) * (h + 2.0 * pad)]);
            self.vertices.extend([w, h]);
            self.vertices.extend(color.0);
            self.vertices.extend(style);
            self.vertices.extend([i, j]);
        }
    }

    unsafe fn flush(&mut self, gl: &glow::Context) {
        if self.vertices.is_empty() {
            return;
        }
        let bytes = std::slice::from_raw_parts(self.vertices.as_ptr().cast::<u8>(), self.vertices.len() * 4);
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
        gl.draw_arrays(glow::TRIANGLES, 0, (self.vertices.len() / FLOATS) as i32);
        self.vertices.clear();
    }

    unsafe fn draw(&mut self, gl: &glow::Context, app: &App, draws: &[Draw], size: (i32, i32), density: f32) {
        self.frame += 1;
        gl.viewport(0, 0, size.0, size.1);
        gl.enable(glow::BLEND);
        gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        gl.use_program(Some(self.program));
        gl.uniform_2_f32(self.screen.as_ref(), size.0 as f32, size.1 as f32);
        gl.bind_vertex_array(Some(self.array));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
        gl.enable(glow::SCISSOR_TEST);
        let full = [0.0, 0.0, size.0 as f32, size.1 as f32];
        let mut clips = vec![full];
        let scissor = |[x0, y0, x1, y1]: [f32; 4]| {
            let (w, h) = ((x1 - x0).max(0.0) as i32, (y1 - y0).max(0.0) as i32);
            gl.scissor(x0 as i32, size.1 - y1 as i32, w, h);
        };
        scissor(full);
        let white = Color::rgb(255, 255, 255);

        for draw in draws {
            match draw {
                &Draw::Rect { x, y, w, h, radius, blur, color } => {
                    let [x, y, w, h, radius, blur] = [x, y, w, h, radius, blur].map(|v| v * density);
                    let radius = radius.min(w / 2.0).min(h / 2.0);
                    self.quad([x, y, w, h], blur + 1.0, color, [radius, blur, 0.0]);
                }
                Draw::Text { x, y, size, width, rtl, color, text } => {
                    let px = |v: f32| (v * density).round() as u32;
                    let style = Style { size: px(*size), width: width.map(px), rtl: *rtl };
                    // Opacity is applied when drawing, so fading reuses the texture.
                    let solid = argb(color.alpha(1.0));
                    let key = Key::Text(text.clone(), style, solid);
                    self.flush(gl);
                    let made = self.texture(gl, key, || app.render_text(text, style, solid));
                    if let Some(t) = made {
                        gl.bind_texture(glow::TEXTURE_2D, Some(t.handle));
                        let rect = [(x * density).round(), (y * density).round(), t.width, t.height];
                        self.quad(rect, 0.0, white.alpha(color.0[3]), [0.0, 0.0, 1.0]);
                        self.flush(gl);
                    }
                }
                Draw::Image { x, y, w, h, radius, alpha, image } => {
                    self.flush(gl);
                    let made = self.texture(gl, Key::Image(image.id()), || match image.source() {
                        Source::Encoded(data) => app.decode_image(data),
                        Source::Rgba { width, height, pixels } => {
                            Some(Bitmap { width: *width, height: *height, rgba: pixels.clone() })
                        }
                    });
                    if let Some(t) = made {
                        gl.bind_texture(glow::TEXTURE_2D, Some(t.handle));
                        let [x, y, w, h, radius] = [*x, *y, *w, *h, *radius].map(|v| v * density);
                        let radius = radius.min(w / 2.0).min(h / 2.0);
                        self.quad([x, y, w, h], 0.0, white.alpha(*alpha), [radius, 0.0, 1.0]);
                        self.flush(gl);
                    }
                }
                &Draw::Clip { x, y, w, h } => {
                    self.flush(gl);
                    let [a, b, c, d] = *clips.last().unwrap_or(&full);
                    let next = [
                        (x * density).max(a),
                        (y * density).max(b),
                        ((x + w) * density).min(c),
                        ((y + h) * density).min(d),
                    ];
                    clips.push(next);
                    scissor(next);
                }
                Draw::Unclip => {
                    self.flush(gl);
                    if clips.len() > 1 {
                        clips.pop();
                    }
                    scissor(*clips.last().unwrap_or(&full));
                }
            }
        }
        self.flush(gl);
        gl.disable(glow::SCISSOR_TEST);

        let frame = self.frame;
        self.textures.retain(|_, t| {
            let keep = frame - t.used < KEEP;
            if !keep {
                gl.delete_texture(t.handle);
            }
            keep
        });
    }
}

/// Runs a GUI until the activity closes. `build` is called once per frame.
pub fn run(app: &App, mut build: impl FnMut(&mut Ui)) {
    let mut gles = Gles::new().expect("OpenGL ES unavailable");
    let mut renderer = None;
    let mut state = UiState::default();
    let mut light_bars = None;
    let (sizes, images) = (RefCell::default(), RefCell::default());
    let start = std::time::Instant::now();
    while app.running() {
        let shown = gles.frame(app, |gl, width, height| unsafe {
            let renderer = renderer.get_or_insert_with(|| Renderer::new(gl).expect("UI shaders"));
            let metrics = app.metrics();
            let input = Input {
                width: width as f32,
                height: height as f32,
                density: metrics.density,
                insets: metrics.insets,
                dark: metrics.dark,
                rtl: metrics.rtl,
                time: start.elapsed().as_secs_f32(),
            };
            let system = System { app, density: metrics.density, sizes: &sizes, images: &images };
            if state.editing() {
                state.keyboard = app.text_input();
            }
            let mut ui = Ui::new(&mut state, &system, input, &app.events());
            build(&mut ui);
            let light = !ui.is_dark();
            if light_bars != Some(light) {
                light_bars = Some(light);
                app.set_light_system_bars(light);
            }
            let background = ui.theme.background.0;
            let draws = ui.finish();
            for request in state.requests.drain(..) {
                match request {
                    InputRequest::Start { text, cursor, kind } => app.start_text_input(&text, cursor, kind),
                    InputRequest::SetText(text) => app.set_input_text(&text),
                    InputRequest::SetCursor(text, cursor) => app.set_input_cursor(&text, cursor),
                    InputRequest::Stop => app.stop_text_input(),
                }
            }
            gl.clear_color(background[0], background[1], background[2], 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            renderer.draw(gl, app, &draws, (width, height), metrics.density);
        });
        if !shown {
            // Do not let input pile up while hidden.
            app.events();
        }
    }
}
