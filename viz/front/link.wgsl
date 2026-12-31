@vertex
fn link_main(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) a: vec2f,
    @location(1) b: vec2f,
    @location(2) half_width: f32,
    @location(3) color: vec3f,
    @location(4) link_radius: f32,
) -> Surface {
    let direction = b - a;
    let half_length = length(direction) * 0.5;
    let tangent = normalize(direction);
    let normal = vec2f(-tangent.y, tangent.x);
    let half_size = vec2f(half_length, half_width);
    let disk_support = max(
        half_length * link_render_ratio * 2.0,
        link_radius * link_render_ratio,
    );
    let extent = vec2f(
        max(half_length, disk_support),
        max(half_width * 2.0, disk_support),
    );
    let offset = quad_corner(vertex_index) * extent;
    let center = (a + b) * 0.5;

    var output: Surface;
    output.position = project(
        center + tangent * offset.x + normal * offset.y,
    );
    output.local = offset / half_size;
    output.color = color;
    output.kind = 0u;
    output.link_half_size = half_size;
    output.link_radius = link_radius;
    return output;
}