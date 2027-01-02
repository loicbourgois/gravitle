# Pilot 03 — Advanced

## Implementation notes

- Delayed-intercept solving uses an analytical upper bound and
  checks early feasible windows with positive turn delays.
- Rollouts track the periodic-image displacement selected by
  `best_intercept`, selecting a new wrapped displacement only
  during waypoint-to-target transitions.
- The nominal rollout begins with the action selected by
  `Controller::command`, including direct both-booster burns.
- Ending an avoidance override preserves `goal_disp`.
  Cached guidance remains unset during the override, so it is
  recomputed when the override ends.
- Navigation and avoidance logic remain isolated within pilot 03.

## Validation

The supplied lint log completed without warnings. The supplied
logs do not identify the evaluated source revision, so they do
not establish validation of individual rollout changes.

Compilation, lint, and evaluation were not rerun for this
documentation-only update. No tests were added.