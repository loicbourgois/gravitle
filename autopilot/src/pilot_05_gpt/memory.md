# Pilot #05

- Command selection uses receding-horizon beam search:
  three four-step segments, retaining two branches between segments.
- Every rollout uses the unchanged Starlight engine through `copy_world`.
- Searches prioritize the earliest predicted target collision; otherwise,
  they rank branches by elapsed time, cumulative asteroid-contact penalties,
  and estimated remaining travel time.
- Guidance derives both-booster translational acceleration and angular
  acceleration from runtime booster/link geometry.
- Turning costs compare the desired acceleration direction with actual
  thrust direction, not the headlight-based ship heading.
- Only the first command segment is executed before replanning.
  Existing target-change cache invalidation remains unchanged.
- Each search performs at most 80 physics steps, excluding copying and scoring.
- Construction performs no navigation planning; search runs inside `command`.
- No tests were added. Lint, timing, and evaluation were not run.
  Supplied reports do not validate these changes.