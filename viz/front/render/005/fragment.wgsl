@vertex
fn scene_main(
    @builtin(vertex_index) vertex_index: u32,
) -> Surface {
    var output: Surface;
    output.position = vec4f(quad_corner(vertex_index), 0.0, 1.0);
    output.local = vec2f(0.0);
    output.color = vec3f(0.0);
    output.kind = 0u;
    output.link_half_size = vec2f(0.0);
    output.link_radius = 0.0;
    return output;
}

@fragment
fn fragment_main(input: Surface) -> @location(0) vec4f {
    let point = world_position(input.position);
    var color = headlight_background(
        point,
        vec3f(0.04),
        particle_render_ratio,
    );
    var top_order = -2.0;

    for (var index = 0u; index < camera.link_count; index += 1u) {
        let link = scene_links[index];
        let center = (link.a + link.b) * 0.5;
        let radius = distance(link.a, link.b) * 0.5 * link_render_ratio;

        if (
            radius > 0.0 &&
            distance(point, center) <= radius &&
            link.render_order >= top_order
        ) {
            color = vec3f(link.red, link.green, link.blue);
            top_order = link.render_order;
        }
    }

    for (
        var index = 0u;
        index < arrayLength(&scene_particles);
        index += 1u
    ) {
        let particle = scene_particles[index];
        let radius = particle.radius * particle_render_ratio;

        if (
            radius > 0.0 &&
            distance(point, particle.center) <= radius &&
            particle.render_order >= top_order
        ) {
            color = particle_color(particle);
            top_order = particle.render_order;
        }
    }

    return vec4f(color, 1.0);
}