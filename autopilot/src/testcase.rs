#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "Level data is shared with evaluation and worker modules."
)]
pub(super) struct TestCase {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) start: [f64; 2],
    pub(super) stars: Vec<[f64; 2]>,
    #[serde(default)]
    pub(super) asteroids: Vec<Asteroid>,
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "Asteroid data is shared with navigation and rendering modules."
)]
pub(super) struct Asteroid {
    pub(super) position: [f64; 2],
    pub(super) diameter: f64,
}