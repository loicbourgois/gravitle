@vertex
fn debug_vertex(
    @builtin(vertex_index) vertex_index: u32,
) -> @builtin(position) vec4f {
    return vec4f(quad_corner(vertex_index), 0.0, 1.0);
}

@fragment
fn debug_fragment(
    @builtin(position) position: vec4f,
) -> @location(0) vec4f {
    let point = world_position(position);
    let half_stroke = 0.5 / camera.pixels_per_unit;
    let cross_radius = 4.0 / camera.pixels_per_unit;
    var color = vec3f(0.0);
    var covered = false;

    for (var index = 0u; index < camera.link_count; index += 1u) {
        let link = scene_links[index];
        let closest = mix(link.a, link.b, link_factor(point, link));

        if (distance(point, closest) <= half_stroke) {
            color = vec3f(0.3, 0.8, 1.0);
            covered = true;
        }
    }

    for (
        var index = 0u;
        index < arrayLength(&scene_particles);
        index += 1u
    ) {
        let particle = scene_particles[index];

        if (particle.render_only != 0.0) {
            continue;
        }

        let offset = point - particle.center;

        if (abs(length(offset) - particle.radius) <= half_stroke) {
            color = vec3f(1.0, 0.8, 0.3);
            covered = true;
        }

        let absolute = abs(offset);
        let horizontal =
            absolute.x <= cross_radius && absolute.y <= half_stroke;
        let vertical =
            absolute.y <= cross_radius && absolute.x <= half_stroke;

        if (horizontal || vertical) {
            color = vec3f(1.0);
            covered = true;
        }
    }

    if (!covered) {
        discard;
    }

    return vec4f(color, 1.0);
}