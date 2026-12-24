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

fn field_weight(offset: vec2f, radius: f32) -> f32 {
    if (radius <= 0.0) {
        return 0.0;
    }

    let local = offset / (param_1 * radius);
    let falloff = max(0.0, 1.0 - dot(local, local));
    return falloff * falloff * param_2;
}

@fragment
fn fragment_main(input: Surface) -> @location(0) vec4f {
    let point = world_position(input.position);
    var density = 0.0;
    var weighted_color = vec3f(0.0);

    for (
        var index = 0u;
        index < arrayLength(&scene_particles);
        index += 1u
    ) {
        let particle = scene_particles[index];
        let weight = field_weight(
            point - particle.center,
            particle.radius * particle_render_ratio,
        );

        density += weight;
        weighted_color += particle_color(particle) * weight;
    }

    for (var index = 0u; index < camera.link_count; index += 1u) {
        let link = scene_links[index];
        let radius = distance(link.a, link.b) * 0.5 * link_render_ratio;

        if (radius > 0.0) {
            let center = (link.a + link.b) * 0.5;
            let weight = field_weight(point - center, radius);

            density += weight;
            weighted_color += vec3f(link.red, link.green, link.blue) * weight;
        }
    }

    // An isolated particle reaches this density at its rendered radius.
    if (density < param_3) {
        return vec4f(
            headlight_background(
                point,
                vec3f(0.04),
                particle_render_ratio,
            ),
            1.0,
        );
    }

    return vec4f(weighted_color / density, 1.0);
}