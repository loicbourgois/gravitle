use std::f64::consts::{PI, TAU};

pub(super) fn torus_distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    torus_delta(b[0] - a[0]).hypot(torus_delta(b[1] - a[1]))
}

pub(super) fn torus_delta(mut value: f64) -> f64 {
    if value > 0.5 {
        value -= 1.0;
    } else if value < -0.5 {
        value += 1.0;
    }

    if !(-0.5..=0.5).contains(&value) {
        value = (value + 0.5).rem_euclid(1.0) - 0.5;
    }

    value
}

pub(super) fn wrap_angle(value: f64) -> f64 {
    (value + PI).rem_euclid(TAU) - PI
}