struct Push {
    angle: f32,
    aspect: f32,
}
var<push_constant> push: Push;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> Vertex {
    let a = push.angle + f32(i) * 2.0944;
    var colors = array<vec3<f32>, 3>(vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0));
    return Vertex(vec4(0.7 * cos(a), 0.7 * sin(a) * push.aspect, 0.0, 1.0), colors[i]);
}

@fragment
fn fs_main(v: Vertex) -> @location(0) vec4<f32> {
    return vec4(v.color, 1.0);
}
