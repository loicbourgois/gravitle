import { materialColor } from "./particle.js";

export const linkLayout = {
  arrayStride: 48,
  stepMode: "instance",
  attributes: [
    { shaderLocation: 0, offset: 0, format: "float32x2" },
    { shaderLocation: 1, offset: 8, format: "float32x2" },
    { shaderLocation: 2, offset: 16, format: "float32" },
    { shaderLocation: 3, offset: 20, format: "float32x3" },
    { shaderLocation: 4, offset: 44, format: "float32" },
  ],
};

export function createLinks(device, particles, links, materials) {
  const valuesPerLink =
    linkLayout.arrayStride / Float32Array.BYTES_PER_ELEMENT;
  const data = new Float32Array(links.length * valuesPerLink);
  const endpointIndexes = new Uint32Array(data.buffer);
  const renderOrders = [];

  links.forEach((link, index) => {
    const a = particles[link.a];
    const b = particles[link.b];
    const priorityA = materials[a.material].link_priority ?? Infinity;
    const priorityB = materials[b.material].link_priority ?? Infinity;
    const materialIndex = priorityA < priorityB ? a.material : b.material;
    const material = materials[materialIndex];
    const order = material.link_render_order ?? -1;
    const offset = index * valuesPerLink;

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

    // Store endpoint indices as u32 values in the shared buffer.
    endpointIndexes[offset + 8] = link.a;
    endpointIndexes[offset + 9] = link.b;
  });

  const buffer = device.createBuffer({
    size: Math.max(linkLayout.arrayStride, data.byteLength),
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