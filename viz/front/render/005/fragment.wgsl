@fragment
fn fragment_main(input: Surface) -> @location(0) vec4f {
    if (input.kind == 1u) {
        if (dot(input.local, input.local) > 1.0) {
            discard;
        }
    } else {
        let offset = input.local * input.link_half_size;
        let radius = input.link_half_size.x * link_render_ratio;

        if (radius <= 0.0 || dot(offset, offset) > radius * radius) {
            discard;
        }
    }

    return vec4f(input.color, 1.0);
}