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
    let support = radius * param_1;

    if (support <= 0.0) {
        return 0.0;
    }

    let local = offset / support;
    let falloff = max(0.0, 1.0 - dot(local, local));
    return falloff * falloff * param_2;
}

fn flow_phase(point: vec2f) -> f32 {
    return dot(point, vec2f(0.12, 0.06)) - camera.time * 0.8;
}

fn background_color(point: vec2f) -> vec3f {
    let phase = flow_phase(point);
    let warp = sin(point.y * 0.07 + camera.time * 0.15);
    let bands = 0.5 + 0.5 * sin(phase + warp * 0.8);
    let ripple = 0.5 + 0.5 * cos(
        point.y * 0.1 - camera.time * 0.2 + sin(phase) * 0.7,
    );

    return mix(
        vec3f(0.02, 0.01, 0.07),
        vec3f(0.025, 0.11, 0.13),
        bands,
    ) * (0.8 + 0.2 * ripple);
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
        let pulse = 0.9 + 0.1 * sin(flow_phase(particle.center));
        let weight = field_weight(
            point - particle.center,
            particle.radius * particle_render_ratio,
        ) * pulse;

        density += weight;
        weighted_color += particle_color(particle) * weight;
    }

    for (var index = 0u; index < camera.link_count; index += 1u) {
        let link = scene_links[index];
        let radius = distance(link.a, link.b) * 0.5 * link_render_ratio;

        if (radius <= 0.0) {
            continue;
        }

        let center = (link.a + link.b) * 0.5;
        let weight = field_weight(point - center, radius);

        if (weight <= 0.0) {
            continue;
        }

        let factor = link_factor(point, link);
        let phase = flow_phase(mix(link.a, link.b, factor));
        let gradient = clamp(factor + 0.2 * sin(phase), 0.0, 1.0);
        let endpoint_color = mix(
            particle_color(scene_particles[link.start]),
            particle_color(scene_particles[link.end]),
            gradient,
        );
        let dominant_color = vec3f(link.red, link.green, link.blue);

        density += weight;
        weighted_color += mix(
            dominant_color,
            endpoint_color,
            0.35,
        ) * weight;
    }

    let material_color = weighted_color / max(density, 0.000001);
    let coverage = smoothstep(
        param_3 * 0.45,
        param_3 * 1.35,
        density,
    );
    let pulse = 0.9 + 0.1 * sin(flow_phase(point));
    let background = headlight_background(
        point,
        background_color(point),
        particle_render_ratio,
    );

    return vec4f(
        mix(background, material_color * pulse, coverage),
        1.0,
    );
}