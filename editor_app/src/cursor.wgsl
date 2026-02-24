struct VertexInput {
    @location(0) position: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
};

@group(0) @binding(0) var<uniform> screen_size: vec2<f32>;
@group(0) @binding(1) var<uniform> cursor_color: vec4<f32>;

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    // Convert from pixel coords to clip space (-1..1)
    let clip_x = (in.position.x / screen_size.x) * 2.0 - 1.0;
    let clip_y = 1.0 - (in.position.y / screen_size.y) * 2.0;
    out.clip_position = vec4<f32>(clip_x, clip_y, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return cursor_color;
}
