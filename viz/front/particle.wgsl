@vertex
fn particle_main(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) center: vec2f,
    @location(1) radius: f32,
    @location(2) color: vec3f,
) -> Surface {
    let local = quad_corner(vertex_index) * 2.0;

    var output: Surface;
    output.position = project(
        center + local * radius * particle_render_ratio,
    );
    output.local = local;
    output.color = color;
    output.kind = 1u;
    output.link_half_size = vec2f(0.0);
    output.link_radius = 0.0;
    return output;
}