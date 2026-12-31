# Reasoning
Separate viewport-size calculation from geometry assembly and GPU allocation. This keeps `createGeometry` focused without changing calculations, iteration order, or public interfaces.

# Executive summary
- Extract a private geometry-size helper.
- Preserve exhaust bounds even when boosters are disabled.
- No refactoring TODOs were present in the supplied files.
- Nothing was run; browser/WebGPU behavior remains unverified.

# Updates

## file://./../../../gravitle/viz/front/graphics.js

### Separate size calculation from geometry creation

Replace `createGeometry` with these complete functions:

````javascript
function calculateGeometrySize(scene, particles, exhaust, catalog) {
  const supportScale = Math.max(2, catalog.parameters?.param_1 ?? 0);
  let width = scene.width;
  let height = scene.height;

  for (const particle of [...particles, ...exhaust]) {
    const support =
      particle.radius * catalog.particle_render_ratio * supportScale;

    if (support <= 0) {
      continue;
    }

    const animation = particle.exhaust;
    const positions = animation
      ? [animation.minimum, animation.maximum].map(distance => ({
        x: animation.originX + animation.directionX * distance,
        y: animation.originY + animation.directionY * distance,
      }))
      : [particle];

    for (const position of positions) {
      width = Math.max(width, 2 * (Math.abs(position.x) + support));
      height = Math.max(height, 2 * (Math.abs(position.y) + support));
    }
  }

  for (const link of scene.links) {
    const a = particles[link.a];
    const b = particles[link.b];
    const radius = Math.max(
      Math.max(a.radius, b.radius) * catalog.link_render_ratio,
      Math.hypot(b.x - a.x, b.y - a.y) *
        0.5 * catalog.link_render_ratio * supportScale,
    );
    const x = (a.x + b.x) / 2;
    const y = (a.y + b.y) / 2;

    width = Math.max(width, 2 * (Math.abs(x) + radius));
    height = Math.max(height, 2 * (Math.abs(y) + radius));
  }

  return { width, height };
}

export function createGeometry(device, scene, catalog, boostersFiring) {
  const particles = scene.particles.map((particle, index) => {
    if (catalog.materials[particle.material].name !== "headlight") {
      return particle;
    }

    const headlightDirection = calculateHeadlightDirection(
      particle,
      index,
      scene,
    );

    return {
      ...particle,
      headlightDirection,
    };
  });

  const exhaust = createBoosterExhaust(
    particles,
    scene.links,
    catalog.materials,
    catalog.exhaust,
  );
  const { width, height } = calculateGeometrySize(
    scene,
    particles,
    exhaust,
    catalog,
  );
  const renderParticles = boostersFiring
    ? [...particles, ...exhaust]
    : particles;

  return {
    width,
    height,
    particles: createParticles(device, renderParticles, catalog.materials),
    links: createLinks(
      device,
      particles,
      scene.links,
      catalog.materials,
    ),
  };
}
````

# Status
REVIEW