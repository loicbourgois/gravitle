# Reasoning

Nodes and wires duplicate the same temperature-update formula. Sharing it keeps the thermal model consistent without changing calculations, update order, or existing interfaces.

# Executive summary

- Extracted the shared temperature update; left other simulation logic unchanged.
- No refactoring TODOs were present in the supplied files.
- Code was not run; changes were reviewed statically.

# Updates

## file://./../../../gravitle/front/flux/index.js

### Add `update_temperature` immediately before the replacement `update_world`

```javascript
function update_temperature(particle, load, thermal_step) {
  const target = 20 + 60 * load ** 2;
  particle.temperature += (target - particle.temperature) * thermal_step;
}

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
    update_temperature(wire, wire.glow, thermal_step);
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

    update_temperature(node, load, thermal_step);
  }
}
```

# Status
REVIEW