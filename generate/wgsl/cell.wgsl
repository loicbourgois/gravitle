struct Cell {
    idx: u32,
    diameter: f32,
    // position
    p: vec2f,
    // previous position
    pp: vec2f,
    // new position
    np: vec2f,
    // delta position
    dp: vec2f,
    direction: vec2f,
    // delta velocity
    dv: vec2f,
    link_response: vec2f,
    collision_response: vec2f,
    collision_response_count: u32,
    activated: u32,
    activated_previous: u32,
    kind: u32,
    user_kind: u32,
    padding: u32,
}
