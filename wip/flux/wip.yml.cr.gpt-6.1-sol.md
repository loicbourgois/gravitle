# Reasoning

The battery-to-battery connection is missing, and wire transfers currently depend on endpoint order. Independent panel buffers also allow unequal production.

Transfers now equalize stored-charge ratios bidirectionally from a shared snapshot. Connection-count weighting prevents simultaneous transfers from overfilling or emptying nodes. Solar panels share one production factor, so equally rated panels produce equally.

# Executive summary

- Add the missing battery connection.
- Make energy transfer and wire animation bidirectional.
- Balance solar production across panels.
- Update the affected documentation.

# Updates

## file://./../../../gravitle/front/flux/index.js

### Replace `create_world`

```js
function create_world() {
  const nodes = [
    ["solar", -32, 22],
    ["solar", -27, 7],
    ["solar", -30, -9],
    ["solar", -34, -24],
    ["battery", -14, 15],
    ["battery", -14, -15],
    ["core", 0, 0],
    ["light", 18, 20],
    ["light", 31, 3],
    ["light", 20, -22],
  ].map(([type, x, y], index) => ({
    ...element_types[type],
    type,
    x,
    y,
    home_x: x,
    home_y: y,
    phase: index * 1.7,
    energy: 0,
    glow: 0,
    production: 0,
    consumption: 0,
    incoming: 0,
    outgoing: 0,
    temperature: 20,
  }));

  const wires = [
    [0, 4], [1, 5], [2, 5], [3, 5],
    [4, 5], [4, 6], [5, 6],
    [6, 7], [6, 8], [6, 9],
  ].map(([source, target]) => {
    const from = nodes[source];
    const to = nodes[target];

    return {
      ...element_types.wire,
      type: "wire",
      from,
      to,
      rate: Math.min(element_types.wire.rate, from.rate, to.rate),
      count: Math.ceil(Math.hypot(to.x - from.x, to.y - from.y) + 3),
      flow: 0,
      glow: 0,
      temperature: 20,
    };
  });

  return {
    nodes,
    wires,
    count: nodes.length + wires.reduce((sum, wire) => sum + wire.count, 0),
  };
}
```

### Replace `update_world`

```js
function update_world(world, time, delta) {
  const thermal_step = 1 - Math.exp(-delta / 6);

  for (const node of world.nodes) {
    node.production = 0;
    node.consumption = 0;
    node.incoming = 0;
    node.outgoing = 0;

    if (node.type !== "core") {
      node.x = node.home_x + Math.sin(time * 0.23 + node.phase) * 0.7;
      node.y = node.home_y + Math.cos(time * 0.19 + node.phase) * 0.6;
    }
  }

  const states = new Map(world.nodes.map((node) => [node, {
    energy: node.energy,
    connections: 0,
  }]));

  for (const wire of world.wires) {
    states.get(wire.from).connections += 1;
    states.get(wire.to).connections += 1;
  }

  for (const wire of world.wires) {
    const from = states.get(wire.from);
    const to = states.get(wire.to);
    const difference = from.energy / wire.from.capacity
      - to.energy / wire.to.capacity;
    const equalization = difference
      / (1 / wire.from.capacity + 1 / wire.to.capacity)
      / Math.max(from.connections, to.connections);
    const amount = Math.sign(equalization) * Math.min(
      Math.abs(equalization),
      wire.rate * delta,
    );

    wire.from.energy -= amount;
    wire.to.energy += amount;
    wire.flow = delta > 0 ? amount / delta : 0;

    const source = amount < 0 ? wire.to : wire.from;
    const target = amount < 0 ? wire.from : wire.to;
    const flow = Math.abs(wire.flow);

    source.outgoing += flow;
    target.incoming += flow;
    wire.glow = flow / wire.rate;
    wire.temperature += (
      20 + 60 * wire.glow ** 2 - wire.temperature
    ) * thermal_step;
  }

  let production_share = delta > 0 ? 1 : 0;

  for (const node of world.nodes) {
    if (node.type === "light") {
      const consumed = Math.min(node.energy, node.rate * delta);
      node.energy -= consumed;
      node.consumption = delta > 0 ? consumed / delta : 0;
    } else if (node.type === "solar" && delta > 0) {
      production_share = Math.min(
        production_share,
        Math.max(0, node.capacity - node.energy) / (node.rate * delta),
      );
    }
  }

  for (const node of world.nodes) {
    if (node.type === "solar") {
      node.production = node.rate * production_share;
      node.energy += node.production * delta;
      node.glow = node.production / node.rate;
    } else if (node.type === "light") {
      node.glow = node.consumption / node.rate;
    } else {
      node.glow = node.energy / node.capacity;
    }

    const load = Math.min(
      1,
      Math.max(
        node.production + node.incoming,
        node.consumption + node.outgoing,
      ) / node.rate,
    );

    node.temperature += (
      20 + 60 * load ** 2 - node.temperature
    ) * thermal_step;
  }
}
```

### Replace `write_particles`

Wire pulses follow the actual transfer direction.

```js
function write_particles(world, data, time) {
  const mode = document.querySelector(
    '#view-controls button[aria-pressed="true"]',
  ).value;
  let offset = 0;

  for (const wire of world.wires) {
    const dx = wire.to.x - wire.from.x;
    const dy = wire.to.y - wire.from.y;
    const length = Math.hypot(dx, dy) || 1;
    const style = particle_style(wire, mode);

    for (let index = 0; index < wire.count; index += 1) {
      const fraction = (index + 1) / (wire.count + 1);
      const bend = Math.sin(Math.PI * fraction) * 0.35
        * Math.sin(time * 0.7 + wire.from.phase + fraction * 4);
      const pulse = 0.65 + 0.35 * Math.sin(
        fraction * 18 - time * 7 * Math.sign(wire.flow),
      );
      const glow = mode === "standard"
        ? 0.35 + 0.65 * wire.glow * pulse
        : style.glow;

      offset = write_particle(
        data,
        offset,
        wire.from.x + dx * fraction - dy / length * bend,
        wire.from.y + dy * fraction + dx / length * bend,
        wire.radius,
        glow,
        style.color,
      );
    }
  }

  for (const node of world.nodes) {
    const style = particle_style(node, mode);
    offset = write_particle(
      data,
      offset,
      node.x,
      node.y,
      node.radius,
      style.glow,
      style.color,
    );
  }
}
```

## file://./../../../gravitle/front/flux/README.md

### Replace `World`

```md
## World

- Four solar panels generate energy.
- One panel connects to the first battery; three connect to the second.
- The batteries connect to each other and to the energy-storing core.
- The core connects separately to three energy-consuming lights.
- Wires have varying lengths and transfer energy in either direction.

The core stays fixed at `(0, 0)` while other elements float gently.
At the default zoom, a diameter-1 wire particle spans 1/100 of the
smaller canvas dimension.
```

### Replace `Energy`

```md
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
```

### Replace `FAQ`

```md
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
```

# Status

REVIEW