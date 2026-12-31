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

fn shadow_strength(
    point: vec2f,
    center: vec2f,
    radius: f32,
) -> f32 {
    if (radius <= 0.0) {
        return 0.0;
    }

    let local = (point - center) / radius - vec2f(0.2, -0.2);
    return 1.0 - smoothstep(0.9, 1.5, length(local));
}

fn shaded_color(
    point: vec2f,
    center: vec2f,
    radius: f32,
    color: vec3f,
) -> vec3f {
    let local = (point - center) / radius;
    let height = sqrt(max(0.0, 1.0 - dot(local, local)));
    let normal = vec3f(local, height);
    let light = normalize(vec3f(-0.5, 0.7, 1.0));
    let diffuse = max(dot(normal, light), 0.0);

    return color * (0.55 + 0.45 * diffuse);
}

fn link_center(link: LinkData) -> vec2f {
    return (link.a + link.b) * 0.5;
}

fn rendered_link_radius(link: LinkData) -> f32 {
    return distance(link.a, link.b) * 0.5 * link_render_ratio;
}

@fragment
fn fragment_main(input: Surface) -> @location(0) vec4f {
    let point = world_position(input.position);
    var shadow = 0.0;

    for (
        var index = 0u;
        index < arrayLength(&scene_particles);
        index += 1u
    ) {
        let particle = scene_particles[index];
        shadow = max(
            shadow,
            shadow_strength(
                point,
                particle.center,
                particle.radius * particle_render_ratio,
            ),
        );
    }

    for (var index = 0u; index < camera.link_count; index += 1u) {
        let link = scene_links[index];
        let radius = rendered_link_radius(link);
        shadow = max(
            shadow,
            shadow_strength(point, link_center(link), radius),
        );
    }

    let background = headlight_background(
        point,
        vec3f(0.04),
        particle_render_ratio,
    );
    var color = mix(background, background * 0.3, shadow * 0.7);
    var top_order = -2.0;

    for (var index = 0u; index < camera.link_count; index += 1u) {
        let link = scene_links[index];
        let center = link_center(link);
        let radius = rendered_link_radius(link);

        if (
            radius > 0.0 &&
            distance(point, center) <= radius &&
            link.render_order >= top_order
        ) {
            color = shaded_color(
                point,
                center,
                radius,
                vec3f(link.red, link.green, link.blue),
            );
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
            color = shaded_color(
                point,
                particle.center,
                radius,
                particle_color(particle),
            );
            top_order = particle.render_order;
        }
    }

    return vec4f(color, 1.0);
}