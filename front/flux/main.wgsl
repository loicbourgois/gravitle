struct Camera {
  size: vec2f,
};

struct VertexOutput {
  @builtin(position) position: vec4f,
  @location(0) local: vec2f,
  @location(1) color: vec4f,
};

@group(0) @binding(0) var<uniform> camera: Camera;

@vertex
fn vertex_main(
  @builtin(vertex_index) index: u32,
  @location(0) position: vec2f,
  @location(1) radius: f32,
  @location(2) glow: f32,
  @location(3) color: vec4f,
) -> VertexOutput {
  var corners = array<vec2f, 6>(
    vec2f(-1, -1), vec2f(1, -1), vec2f(-1, 1),
    vec2f(-1, 1), vec2f(1, -1), vec2f(1, 1),
  );

  let local = corners[index];
  var output: VertexOutput;
  output.position = vec4f(
    (position + local * radius) / camera.size * 2.0,
    0.0,
    1.0,
  );
  output.local = local;
  output.color = vec4f(color.rgb * glow, color.a);
  return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4f {
  let distance = length(input.local);
  let edge = max(fwidth(distance), 0.001);
  let alpha = 1.0 - smoothstep(1.0 - edge, 1.0, distance);
  return vec4f(input.color.rgb, input.color.a * alpha);
}