//! A spinning triangle in OpenGL ES 3.

use randroid::App;
use randroid_gles::{glow::HasContext, glow, Gles};

randroid::main!(run);

const VERTEX: &str = "#version 300 es
uniform float angle;
uniform float aspect;
out vec3 color;
void main() {
    float a = angle + float(gl_VertexID) * 2.0944;
    gl_Position = vec4(0.7 * cos(a), 0.7 * sin(a) * aspect, 0.0, 1.0);
    color = vec3(gl_VertexID == 0, gl_VertexID == 1, gl_VertexID == 2);
}";

const FRAGMENT: &str = "#version 300 es
precision mediump float;
in vec3 color;
out vec4 result;
void main() { result = vec4(color, 1.0); }";

unsafe fn program(gl: &glow::Context) -> Result<glow::Program, String> {
    let program = gl.create_program()?;
    for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            return Err(gl.get_shader_info_log(shader));
        }
        gl.attach_shader(program, shader);
    }
    gl.link_program(program);
    if !gl.get_program_link_status(program) {
        return Err(gl.get_program_info_log(program));
    }
    Ok(program)
}

fn run(app: &App) {
    let mut gles = Gles::new().expect("OpenGL ES unavailable");
    let mut built = None;
    let mut angle = 0.0f32;
    while app.running() {
        app.events();
        gles.frame(app, |gl, width, height| unsafe {
            let program = *built.get_or_insert_with(|| {
                randroid::log("OpenGL ES ready");
                program(gl).expect("shader")
            });
            gl.viewport(0, 0, width, height);
            gl.clear_color(0.07, 0.08, 0.13, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.use_program(Some(program));
            gl.uniform_1_f32(gl.get_uniform_location(program, "angle").as_ref(), angle);
            gl.uniform_1_f32(gl.get_uniform_location(program, "aspect").as_ref(), width as f32 / height as f32);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            angle += 0.02;
        });
    }
}
