# Starlight particle rendering

## Inputs and configuration

- `draw_particles(gravitle, world, memory, view)` renders the local world
  using player kind `"m"`.
- `draw_ship_only(gravitle, world, memory, view, player_kind = "g")`
  renders ships, including ghosts.
- Particle and link data are read from WebAssembly memory using world
  pointers, counts, and the corresponding structure sizes.
- The view supplies `draw_disk_multi`, `center`, and `darkmode`.
- Colors come from `get_color(kind, activated, layer, player_kind)`.
  Material precedence comes from `link_color_priority`.
- Settings are hard-coded; Viz render ratios do not apply here.
  Sizes below are diameters passed to `draw_disk_multi`.

## Stars

Each star contains a central disk and six surrounding disks, spaced
at 60-degree intervals. `COUNT = 6` and `SIZE = 1`, so every disk has
the particle's diameter.

Surrounding disk centers are offset by
`diameter * (SIZE + 1) * space`:

- Unlighted stars use `SPACE_1 = 0.175`.
- Lighted stars use `SPACE_2 = 0.3`.

Lighted stars for player kind `"m"` also receive 16 yellow glow disks
with color `#ffff0004` and diameters `diameter * i * 2`, for `i = 0..15`.
This glow does not depend on dark mode.

## Ship rendering order

1. Lighted stars and their local-player glow.
2. Boosters: exhaust first, then the body disk.
3. Armor, core, and headlight body disks.
4. Links, in core, headlight, armor, then booster order.
5. Headlight beams, only in dark mode.

Body and star disks use color layer 0.

### Boosters

Activated boosters draw two exhaust disks. Their positions are the
apparent position plus the direction vector multiplied by:

- `0.007 + Math.random() * 0.003`, diameter `0.7 * diameter`, layer 2.
- `0.005 + Math.random() * 0.001`, diameter `0.9 * diameter`, layer 1.

The direction vector is used without normalization.

### Links

The endpoint with the lower `link_color_priority` supplies the material;
ties select the second endpoint. Only links whose selected material is
core, headlight, armor, or booster are drawn.

The wrapped apparent-position separation is halved. Two disks are drawn
at the first endpoint's physical position plus that delta and the second
endpoint's physical position minus it. Each disk uses 0.75 times its
endpoint's diameter.

Link colors use activation 0 and layer 0.

### Headlights

A zero-length direction produces no beam. Otherwise, the direction is
normalized and 16 disks are drawn forward.

For `step = 0..15`, both distance from the apparent position and disk
diameter are `step * diameter`.

- Player kind `"m"` uses `#ff880010`.
- Player kind `"g"` uses `#ff880001`.
- Other player kinds receive no beam.

## Full-world rendering order

1. For each core, set the camera center to
   `particle.ap + particle.dp * 20`; the last core wins.
   Draw unlighted stars during the same pass.
2. Render the local ship using player kind `"m"`.
3. Draw asteroids at their apparent positions and particle diameters.

Asteroids use their layer-0 material color, overridden with `#102`
in dark mode.
