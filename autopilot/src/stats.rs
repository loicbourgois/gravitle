#[derive(serde::Serialize)]
#[expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "Evaluation data is shared with the parent and report modules."
)]
pub(super) struct Stats {
    pub(super) autopilot_id: &'static str,
    pub(super) autopilot: &'static str,
    pub(super) test_id: String,
    pub(super) test_case: String,
    pub(super) max_steps: u32,
    pub(super) steps: u32,
    pub(super) aborted_steps: u32,
    pub(super) success: bool,
    pub(super) end_condition: &'static str,
    pub(super) stars_total: usize,
    pub(super) stars_lighted: usize,
    pub(super) targets: Vec<[f64; 2]>,
    pub(super) planned_distance: f64,
    pub(super) path_length: f64,
    pub(super) asteroid_contact_steps: u32,
    pub(super) fuel_used: u64,
    pub(super) victory_duration: Option<u32>,
    pub(super) final_center: [f64; 2],
    pub(super) elapsed_ms: f64,
}