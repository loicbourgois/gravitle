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