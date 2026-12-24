# Reasoning

Renderer `011` uses `link_radius`, currently derived from endpoint particle sizes. Deriving it from half the link’s physical length keeps link sizing independent of particle sizes and consistent with the other renderers.

# Executive summary

- Calculate link disk radius from link length.
- Preserve material priority, render order, and GPU buffer layout.

# Updates

## file://./../../../gravitle/viz/front/link.js

### Correct link radius calculation

```javascript
export function createLinks(device, particles, links, materials) {
  const data = new Float32Array(links.length * 12);
  const indexes = new Uint32Array(data.buffer);
  const renderOrders = [];

  links.forEach((link, index) => {
    const a = particles[link.a];
    const b = particles[link.b];
    const priorityA = materials[a.material].link_priority ?? Infinity;
    const priorityB = materials[b.material].link_priority ?? Infinity;
    const materialIndex = priorityA < priorityB ? a.material : b.material;
    const material = materials[materialIndex];
    const order = material.link_render_order ?? -1;
    const offset = index * 12;

    renderOrders.push(order);
    data.set([
      a.x, a.y,
      b.x, b.y,
      0.25,
      ...materialColor(material, materialIndex),
      0, 0,
      order,
      Math.hypot(b.x - a.x, b.y - a.y) / 2,
    ], offset);

    indexes[offset + 8] = link.a;
    indexes[offset + 9] = link.b;
  });

  const buffer = device.createBuffer({
    size: Math.max(48, data.byteLength),
    usage:
      GPUBufferUsage.VERTEX |
      GPUBufferUsage.STORAGE |
      GPUBufferUsage.COPY_DST,
  });

  if (data.byteLength > 0) {
    device.queue.writeBuffer(buffer, 0, data);
  }

  return { buffer, count: links.length, renderOrders };
}
```

# Status

REVIEW