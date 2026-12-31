export const particleLayout = {
  arrayStride: 40,
  stepMode: "instance",
  attributes: [
    { shaderLocation: 0, offset: 0, format: "float32x2" },
    { shaderLocation: 1, offset: 8, format: "float32" },
    { shaderLocation: 2, offset: 12, format: "float32x3" },
  ],
};

const colors = [
  [0.55, 0.68, 0.85],
  [0.95, 0.55, 0.25],
  [0.78, 0.45, 0.28],
  [0.45, 0.85, 0.65],
  [0.95, 0.90, 0.55],
  [0.65, 0.68, 0.72],
];

const materialColors = new Map([
  ["armor", [2 / 3, 2 / 3, 1]],
  ["headlight", [2 / 3, 2 / 3, 1]],
  ["core", [1, 1, 2 / 3]],
  ["booster", [1, 2 / 3, 0]],
]);

function parseHexColor(color) {
  return [1, 3, 5].map(start =>
    Number.parseInt(color.slice(start, start + 2), 16) / 255,
  );
}

export function materialColor(material, index) {
  if (material.color) {
    return parseHexColor(material.color);
  }

  return materialColors.get(material.name) ?? colors[index % colors.length];
}

export function createParticles(device, particles, materials) {
  const valuesPerParticle =
    particleLayout.arrayStride / Float32Array.BYTES_PER_ELEMENT;
  const data = new Float32Array(particles.length * valuesPerParticle);
  const renderOrders = [];
  const animations = [];

  particles.forEach((particle, index) => {
    const material = materials[particle.material];
    const order = particle.renderOrder ?? material.render_order ?? -1;
    const offset = index * valuesPerParticle;

    renderOrders.push(order);
    data.set([
      particle.x,
      particle.y,
      particle.radius,
      ...(particle.color ?? materialColor(material, particle.material)),
      order,
      Number(particle.renderOnly === true),
      particle.headlightDirection?.x ?? 0,
      particle.headlightDirection?.y ?? 0,
    ], offset);

    if (particle.exhaust) {
      animations.push({ ...particle.exhaust, offset });
    }
  });

  const buffer = device.createBuffer({
    size: Math.max(particleLayout.arrayStride, data.byteLength),
    usage:
      GPUBufferUsage.VERTEX |
      GPUBufferUsage.STORAGE |
      GPUBufferUsage.COPY_DST,
  });

  if (data.byteLength > 0) {
    device.queue.writeBuffer(buffer, 0, data);
  }

  return {
    buffer,
    count: particles.length,
    renderOrders,

    animate() {
      if (animations.length === 0) {
        return;
      }

      for (const animation of animations) {
        const distance = animation.minimum +
          Math.random() * (animation.maximum - animation.minimum);

        data[animation.offset] =
          animation.originX + animation.directionX * distance;
        data[animation.offset + 1] =
          animation.originY + animation.directionY * distance;
      }

      device.queue.writeBuffer(buffer, 0, data);
    },
  };
}

export function createBoosterExhaust(
  particles,
  links,
  materials,
  settings,
) {
  const { distance_1_ratio = 1, ...layerSettings } = settings;
  const directions = particles.map(() => ({ x: 0, y: 0 }));
  const layers = Object.entries(layerSettings)
    .sort(([a], [b]) => Number(b.slice(8)) - Number(a.slice(8)))
    .map(([, layer]) => ({
      ...layer,
      color: parseHexColor(layer.color),
    }));

  for (const link of links) {
    const a = particles[link.a];
    const b = particles[link.b];
    const dx = a.x - b.x;
    const dy = a.y - b.y;
    const length = Math.hypot(dx, dy);

    if (length === 0) {
      continue;
    }

    directions[link.a].x += dx / length;
    directions[link.a].y += dy / length;
    directions[link.b].x -= dx / length;
    directions[link.b].y -= dy / length;
  }

  const exhaust = [];

  particles.forEach((particle, index) => {
    if (materials[particle.material].name !== "booster") {
      return;
    }

    const direction = directions[index];
    const length = Math.hypot(direction.x, direction.y);
    const x = length > 1e-6 ? direction.x / length : 0;
    const y = length > 1e-6 ? direction.y / length : -1;

    for (const layer of layers) {
      const minimum = layer.distance_1 * distance_1_ratio;
      const maximum = minimum + layer.distance_2;

      exhaust.push({
        x: particle.x + x * maximum,
        y: particle.y + y * maximum,
        radius: particle.radius * layer.size,
        material: particle.material,
        color: layer.color,
        renderOrder: layer.render_order ?? -2,
        renderOnly: true,
        exhaust: {
          originX: particle.x,
          originY: particle.y,
          directionX: x,
          directionY: y,
          minimum,
          maximum,
        },
      });
    }
  });

  return exhaust;
}