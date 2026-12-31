//! Draws the frame with OpenGL ES, using the phone's own Roboto for text.

use crate::{Color, Draw, Input, TextMeasure, Ui, UiState};
use fontdue::{Font, FontSettings, Metrics};
use randroid::App;
use randroid_gles::{glow, glow::HasContext, Gles};
use std::collections::HashMap;

const ATLAS: usize = 1024;
/// position, local, size, color, radius, blur, mode
const FLOATS: usize = 13;

struct SystemFont(Font);

impl SystemFont {
    fn load() -> Option<Self> {
        ["RobotoStatic-Regular.ttf", "Roboto-Regular.ttf", "DroidSans.ttf"].iter().find_map(|name| {
            let data = std::fs::read(format!("/system/fonts/{name}")).ok()?;
            Font::from_bytes(data, FontSettings::default()).ok().map(Self)
        })
    }
}

impl TextMeasure for SystemFont {
    fn width(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.0.metrics(c, size).advance_width).sum()
    }
}

const VERTEX: &str = "#version 300 es
layout(location = 0) in vec2 position;
layout(location = 1) in vec2 local;
layout(location = 2) in vec2 size;
layout(location = 3) in vec4 color;
layout(location = 4) in vec3 style; // radius, blur, mode
uniform vec2 screen;
out vec2 v_local;
out vec2 v_size;
out vec4 v_color;
out vec3 v_style;
void main() {
    gl_Position = vec4(position.x / screen.x * 2.0 - 1.0, 1.0 - position.y / screen.y * 2.0, 0.0, 1.0);
    v_local = local;
    v_size = size;
    v_color = color;
    v_style = style;
}";

const FRAGMENT: &str = "#version 300 es
precision highp float;
in vec2 v_local;
in vec2 v_size;
in vec4 v_color;
in vec3 v_style;
uniform sampler2D atlas;
out vec4 result;
void main() {
    float alpha;
    if (v_style.z > 0.5) {
        alpha = texture(atlas, v_local).r;
    } else {
        // Signed distance to a rounded box gives smooth edges and soft shadows.
        vec2 q = abs(v_local) - v_size * 0.5 + v_style.x;
        float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - v_style.x;
        float soft = max(v_style.y, 0.75);
        alpha = 1.0 - smoothstep(-soft, soft, d);
    }
    result = vec4(v_color.rgb, v_color.a * alpha);
}";

#[derive(Clone, Copy)]
struct Glyph {
    metrics: Metrics,
    u: usize,
    v: usize,
}

struct Renderer {
    program: glow::Program,
    array: glow::VertexArray,
    buffer: glow::Buffer,
    atlas: glow::Texture,
    screen: Option<glow::UniformLocation>,
    glyphs: HashMap<(char, u32), Glyph>,
    /// Next free spot in the atlas, and the height of the current shelf.
    cursor: (usize, usize, usize),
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
        for (i, count) in [2, 2, 2, 4, 3].into_iter().enumerate() {
            gl.enable_vertex_attrib_array(i as u32);
            gl.vertex_attrib_pointer_f32(i as u32, count, glow::FLOAT, false, (FLOATS * 4) as i32, offset);
            offset += count * 4;
        }

        let atlas = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(atlas));
        gl.tex_storage_2d(glow::TEXTURE_2D, 1, glow::R8, ATLAS as i32, ATLAS as i32);
        for (key, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR)] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
        }
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);

        Ok(Self {
            screen: gl.get_uniform_location(program, "screen"),
            program,
            array,
            buffer,
            atlas,
            glyphs: HashMap::new(),
            cursor: (0, 0, 0),
            vertices: Vec::new(),
        })
    }

    /// Returns the glyph, rasterising and uploading it on first use.
    unsafe fn glyph(&mut self, gl: &glow::Context, font: &Font, c: char, px: u32) -> Option<Glyph> {
        if let Some(glyph) = self.glyphs.get(&(c, px)) {
            return Some(*glyph);
        }
        let (metrics, bitmap) = font.rasterize(c, px as f32);
        let (w, h) = (metrics.width, metrics.height);
        let (mut x, mut y, mut shelf) = self.cursor;
        if x + w + 1 > ATLAS {
            (x, y, shelf) = (0, y + shelf, 0);
        }
        if y + h + 1 > ATLAS {
            // Full: draw what refers to the old contents, then start over.
            self.flush(gl);
            self.glyphs.clear();
            (x, y, shelf) = (0, 0, 0);
        }
        if w + 1 > ATLAS || h + 1 > ATLAS {
            return None;
        }
        if w > 0 && h > 0 {
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                x as i32,
                y as i32,
                w as i32,
                h as i32,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&bitmap)),
            );
        }
        self.cursor = (x + w + 1, y, shelf.max(h + 1));
        let glyph = Glyph { metrics, u: x, v: y };
        self.glyphs.insert((c, px), glyph);
        Some(glyph)
    }

    /// `quad` is x, y, w, h in pixels; `local` the values at opposite corners.
    fn quad(&mut self, quad: [f32; 4], local: [f32; 4], size: [f32; 2], color: Color, style: [f32; 3]) {
        let [x, y, w, h] = quad;
        for (i, j) in [(0, 0), (1, 0), (0, 1), (0, 1), (1, 0), (1, 1)] {
            self.vertices.extend([x + w * i as f32, y + h * j as f32]);
            self.vertices.extend([local[2 * i], local[2 * j + 1]]);
            self.vertices.extend(size);
            self.vertices.extend(color.0);
            self.vertices.extend(style);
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

    unsafe fn draw(&mut self, gl: &glow::Context, font: &Font, draws: &[Draw], size: (i32, i32), density: f32) {
        gl.viewport(0, 0, size.0, size.1);
        gl.enable(glow::BLEND);
        gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        gl.use_program(Some(self.program));
        gl.uniform_2_f32(self.screen.as_ref(), size.0 as f32, size.1 as f32);
        gl.bind_vertex_array(Some(self.array));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
        gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas));

        for draw in draws {
            match draw {
                &Draw::Rect { x, y, w, h, radius, blur, color } => {
                    let [x, y, w, h, radius, blur] = [x, y, w, h, radius, blur].map(|v| v * density);
                    let radius = radius.min(w / 2.0).min(h / 2.0);
                    let pad = blur + 1.0;
                    let (hw, hh) = (w / 2.0 + pad, h / 2.0 + pad);
                    self.quad(
                        [x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad],
                        [-hw, -hh, hw, hh],
                        [w, h],
                        color,
                        [radius, blur, 0.0],
                    );
                }
                Draw::Text { x, y, size, color, text } => {
                    let px = (size * density).round() as u32;
                    // The line box is 1.35 × size; this centres Roboto in it.
                    let baseline = (y * density + px as f32 * 1.03).round();
                    let mut pen = x * density;
                    for c in text.chars() {
                        let Some(g) = self.glyph(gl, font, c, px) else { continue };
                        let m = g.metrics;
                        let (w, h) = (m.width as f32, m.height as f32);
                        let top = baseline - h - m.ymin as f32;
                        let uv = |v: usize| v as f32 / ATLAS as f32;
                        self.quad(
                            [(pen + m.xmin as f32).round(), top, w, h],
                            [uv(g.u), uv(g.v), uv(g.u + m.width), uv(g.v + m.height)],
                            [0.0, 0.0],
                            *color,
                            [0.0, 0.0, 1.0],
                        );
                        pen += m.advance_width;
                    }
                }
            }
        }
        self.flush(gl);
    }
}

/// Runs a GUI until the activity closes. `build` is called once per frame.
pub fn run(app: &App, mut build: impl FnMut(&mut Ui)) {
    let font = SystemFont::load().expect("no system font");
    let mut gles = Gles::new().expect("OpenGL ES unavailable");
    let mut renderer = None;
    let mut state = UiState::default();
    let mut light_bars = None;
    while app.running() {
        let shown = gles.frame(app, |gl, width, height| unsafe {
            let renderer = renderer.get_or_insert_with(|| Renderer::new(gl).expect("UI shaders"));
            let metrics = app.metrics();
            let input = Input {
                width: width as f32,
                height: height as f32,
                density: metrics.density,
                insets: metrics.insets,
            };
            let mut ui = Ui::new(&mut state, &font, input, metrics.dark, &app.events());
            build(&mut ui);
            let light = !ui.is_dark();
            if light_bars != Some(light) {
                light_bars = Some(light);
                app.set_light_system_bars(light);
            }
            let background = ui.theme.background.0;
            let draws = ui.finish();
            gl.clear_color(background[0], background[1], background[2], 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            renderer.draw(gl, &font.0, &draws, (width, height), metrics.density);
        });
        if !shown {
            // Do not let input pile up while hidden.
            app.events();
        }
    }
}
