struct Camera {
    extent: vec2f,
    pixels_per_unit: f32,
    link_count: u32,
    time: f32,
}

struct Surface {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) color: vec3f,
    @location(2) @interpolate(flat) kind: u32,
    @location(3) @interpolate(flat) link_half_size: vec2f,
    @location(4) @interpolate(flat) link_radius: f32,
}

struct ParticleData {
    center: vec2f,
    radius: f32,
    red: f32,
    green: f32,
    blue: f32,
    render_order: f32,
    render_only: f32,
    headlight_direction: vec2f,
}
fn inside_disk(
    point: vec2f,
    center: vec2f,
    radius: f32,
) -> bool {
    let offset = point - center;
    return radius > 0.0 && dot(offset, offset) <= radius * radius;
}

fn headlight_background(
    point: vec2f,
    background: vec3f,
    render_ratio: f32,
) -> vec3f {
    var color = background;

    if (render_ratio <= 0.0) {
        return color;
    }

    for (
        var index = 0u;
        index < arrayLength(&scene_particles);
        index += 1u
    ) {
        let particle = scene_particles[index];
        let direction_length = length(particle.headlight_direction);

        if (direction_length == 0.0) {
            continue;
        }

        let forward = particle.headlight_direction / direction_length;
        let diameter = particle.radius * 2.0;

        for (var step = 0u; step < 16u; step += 1u) {
            let beam_size = f32(step) * diameter;
            let center = particle.center + forward * beam_size;
            let radius = beam_size * 0.5 * render_ratio;

            if (inside_disk(point, center, radius)) {
                color = mix(
                    color,
                    vec3f(1.0, 136.0 / 255.0, 0.0),
                    16.0 / 255.0,
                );
            }
        }
    }

    return color;
}

struct LinkData {
    a: vec2f,
    b: vec2f,
    half_width: f32,
    red: f32,
    green: f32,
    blue: f32,
    start: u32,
    end: u32,
    render_order: f32,
    link_radius: f32,
}

@group(0) @binding(0)
var<uniform> camera: Camera;

@group(0) @binding(1)
var<storage, read> scene_particles: array<ParticleData>;

@group(0) @binding(2)
var<storage, read> scene_links: array<LinkData>;

fn project(position: vec2f) -> vec4f {
    return vec4f(
        position * camera.pixels_per_unit / camera.extent * 2.0,
        0.0,
        1.0,
    );
}

fn world_position(position: vec4f) -> vec2f {
    return vec2f(
        position.x - camera.extent.x * 0.5,
        camera.extent.y * 0.5 - position.y,
    ) / camera.pixels_per_unit;
}

fn particle_color(particle: ParticleData) -> vec3f {
    return vec3f(particle.red, particle.green, particle.blue);
}

fn link_factor(point: vec2f, link: LinkData) -> f32 {
    let direction = link.b - link.a;
    return clamp(
        dot(point - link.a, direction) / dot(direction, direction),
        0.0,
        1.0,
    );
}

fn quad_corner(index: u32) -> vec2f {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0),
        vec2f(1.0, -1.0),
        vec2f(-1.0, 1.0),
        vec2f(-1.0, 1.0),
        vec2f(1.0, -1.0),
        vec2f(1.0, 1.0),
    );
    return corners[index];
}