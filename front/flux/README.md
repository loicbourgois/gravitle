# Gravitle — Flux

A top-down energy simulation rendered as particles using WebGPU.

## Start

Open the page over HTTPS or localhost in a WebGPU-capable browser.
The simulation starts automatically. If WebGPU initialization fails,
an error appears at the bottom of the page.

## World

- Four solar panels generate energy.
- One panel connects to the first battery; three connect to the second.
- The batteries connect to each other and to the energy-storing core.
- The core connects separately to three energy-consuming lights.
- Wires have varying lengths and transfer energy in either direction.

The core stays fixed at `(0, 0)` while other elements float gently.
At the default zoom, a diameter-1 wire particle spans 1/100 of the
smaller canvas dimension.

## Views

Use the mode buttons in the top-right corner.
The selected mode is marked `✔ <mode>`.

- **standard:** element colors with energy activity.
- **storage:** brightness increases linearly with stored energy divided
  by capacity. Wires do not store energy.
- **production / consumption:** blue indicates production or charging;
  orange indicates consumption or discharging. Brightness is relative
  to rated flow; wire brightness shows throughput.
- **temperature:** simulated temperature, from blue at 20 °C to red
  at 80 °C.


## Formulas

### Scale and time

- Diameters are twice the configured radii: solar 3, battery 5,
  core 11, light 2, and wire 1.
- One world unit spans 1/100 of the smaller canvas dimension.
- Each simulation step uses a fixed `dt = 1 / 60` simulated second.
- Each rendered frame runs `steps_per_frame` steps, currently 1.
- Elapsed real time does not affect step size or steps per frame.
- Floating motion and wire animation use simulation time.
- Energy uses arbitrary units; rates use energy units per simulated second.

### Energy

Each step transfers energy from a shared snapshot, consumes energy in
lights, then generates solar energy.

Wire endpoints are not directional. Transfers move energy from higher
to lower stored-charge ratios.

For each node, snapshot its energy and count its connections. For each
wire with endpoints `a` and `b`:

- `wire_rate = min(configured wire rate, a.rate, b.rate)`.
- `difference = a.energy / a.capacity - b.energy / b.capacity`.
- `equalization = difference / (1 / a.capacity + 1 / b.capacity)`.
- `equalization /= max(a.connections, b.connections)`.
- `transfer = sign(equalization) * min(abs(equalization), wire_rate * dt)`.

Subtract the signed transfer from `a` and add it to `b`.
Connection-count weighting keeps simultaneous transfers within each
node's available energy and storage space. Received energy becomes
available for forwarding next step.

Light consumption is `min(energy, rate * dt)`.

After transfers, all solar panels share one production factor:

- `production_share = min(1, min(panel free space / (panel.rate * dt)))`.
- `production = panel.rate * production_share`.
- `generated = production * dt`.

Free space is clamped to zero or above. When `dt` is zero,
`production_share` is zero. Equally rated panels always produce equally;
a constrained panel reduces production across all panels.

Transfers conserve energy. Generation adds energy; lights remove it.
Consumption and wire throughput are their per-step amounts divided by
`dt`, or zero when `dt` is zero. Wire throughput uses the absolute
transfer amount. Node incoming and outgoing rates follow the actual
transfer direction.

### Temperature

For nodes:

- `load = min(1, max(production + incoming, consumption + outgoing) / rate)`

For wires:

- `load = flow / rate`

All elements start at 20 °C and update using:

- `target = 20 + 60 * load²`
- `temperature += (target - temperature) * (1 - exp(-dt / 6))`

### View brightness

- Storage: `energy / capacity`; wires have zero storage brightness.
- Activity: `min(1, max(p, c) / rate)`, where solar uses actual production
  for `p`, lights use actual consumption for `c`, and batteries/core use
  incoming and outgoing rates respectively. Unused terms are zero.
- Wire activity: `flow / rate`.
- Temperature color position: `clamp((temperature - 20) / 60, 0, 1)`,
  interpolating from blue to red.


# FAQ

> In storage mode, why is a solar panel marked as full?

Each panel has a 4-unit energy buffer. Storage brightness shows
`energy / capacity`, not production. A nearly full panel can continue
producing as transfers free space.

> In production mode, why are solar panels dim or invisible?

Brightness shows actual production. All panels share the production
factor permitted by the most constrained panel's remaining space after
transfers. Equally rated panels dim together rather than one shutting
down while others continue producing.
