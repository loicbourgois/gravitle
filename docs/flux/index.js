import { element_types } from "./config.js";

function show_error(error) {
  const status = document.querySelector("#status");
  status.textContent = error instanceof Error ? error.message : String(error);
  status.hidden = false;
}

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

function particle_style(particle, mode) {
  if (mode === "storage") {
    return {
      color: particle.color,
      glow: particle.capacity ? particle.energy / particle.capacity : 0,
    };
  }

  if (mode === "temperature") {
    const heat = Math.max(0, Math.min(1, (particle.temperature - 20) / 60));
    return {
      color: [
        0.15 + 0.85 * heat,
        0.45 - 0.3 * heat,
        1 - 0.9 * heat,
        1,
      ],
      glow: 1,
    };
  }

  if (mode === "activity") {
    if (particle.type === "wire") {
      return { color: particle.color, glow: particle.glow };
    }

    let production = particle.incoming;
    let consumption = particle.outgoing;

    if (particle.type === "solar") {
      production = particle.production;
      consumption = 0;
    } else if (particle.type === "light") {
      production = 0;
      consumption = particle.consumption;
    }

    const share = production / (production + consumption || 1);
    return {
      color: [
        1 - 0.8 * share,
        0.35 + 0.25 * share,
        0.15 + 0.85 * share,
        1,
      ],
      glow: Math.min(1, Math.max(production, consumption) / particle.rate),
    };
  }

  return {
    color: particle.color,
    glow: 0.35 + 0.65 * particle.glow,
  };
}
function write_particle(data, offset, x, y, radius, glow, color) {
  data[offset] = x;
  data[offset + 1] = y;
  data[offset + 2] = radius;
  data[offset + 3] = glow;
  data[offset + 4] = color[0];
  data[offset + 5] = color[1];
  data[offset + 6] = color[2];
  data[offset + 7] = color[3];
  return offset + 8;
}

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


async function main() {
  if (!navigator.gpu) {
    throw new Error(
      "WebGPU is unavailable. Use a supported browser over HTTPS or localhost.",
    );
  }

  const adapter = await navigator.gpu.requestAdapter();
  if (!adapter) {
    throw new Error("No WebGPU adapter is available.");
  }

  const device = await adapter.requestDevice();
  let running = true;

  device.lost.then((info) => {
    running = false;
    show_error(`WebGPU device lost: ${info.message || info.reason}`);
  });

  device.addEventListener("uncapturederror", (event) => {
    running = false;
    show_error(event.error);
  });

  const canvas = document.querySelector("canvas");
  const context = canvas.getContext("webgpu");
  if (!context) {
    throw new Error("Unable to create a WebGPU canvas context.");
  }

  const format = navigator.gpu.getPreferredCanvasFormat();
  context.configure({ device, format, alphaMode: "opaque" });

  const response = await fetch(new URL("./main.wgsl", import.meta.url));
  if (!response.ok) {
    throw new Error(`Unable to load main.wgsl (${response.status}).`);
  }

  const shader = device.createShaderModule({ code: await response.text() });
  const pipeline = await device.createRenderPipelineAsync({
    layout: "auto",
    vertex: {
      module: shader,
      entryPoint: "vertex_main",
      buffers: [{
        arrayStride: 32,
        stepMode: "instance",
        attributes: [
          { shaderLocation: 0, offset: 0, format: "float32x2" },
          { shaderLocation: 1, offset: 8, format: "float32" },
          { shaderLocation: 2, offset: 12, format: "float32" },
          { shaderLocation: 3, offset: 16, format: "float32x4" },
        ],
      }],
    },
    fragment: {
      module: shader,
      entryPoint: "fragment_main",
      targets: [{
        format,
        blend: {
          color: {
            srcFactor: "src-alpha",
            dstFactor: "one-minus-src-alpha",
          },
          alpha: {
            srcFactor: "one",
            dstFactor: "one-minus-src-alpha",
          },
        },
      }],
    },
  });

  const world = create_world();
  const particle_data = new Float32Array(world.count * 8);
  const camera_data = new Float32Array(2);
  const particle_buffer = device.createBuffer({
    size: particle_data.byteLength,
    usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
  });
  const camera_buffer = device.createBuffer({
    size: 16,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });
  const bind_group = device.createBindGroup({
    layout: pipeline.getBindGroupLayout(0),
    entries: [{ binding: 0, resource: { buffer: camera_buffer } }],
  });

  const step_duration = 1 / 60;
  const steps_per_frame = 1;
  let step_count = 0;

  function frame() {
    if (!running) {
      return;
    }

    const css_width = Math.max(1, canvas.clientWidth);
    const css_height = Math.max(1, canvas.clientHeight);
    const limit = device.limits.maxTextureDimension2D;
    const ratio = Math.min(
      window.devicePixelRatio || 1,
      limit / css_width,
      limit / css_height,
    );
    const width = Math.max(1, Math.floor(css_width * ratio));
    const height = Math.max(1, Math.floor(css_height * ratio));

    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }

    const smallest = Math.min(width, height);
    camera_data[0] = 100 * width / smallest;
    camera_data[1] = 100 * height / smallest;

    for (let index = 0; index < steps_per_frame; index += 1) {
      step_count += 1;
      update_world(world, step_count * step_duration, step_duration);
    }

    write_particles(world, particle_data, step_count * step_duration);
    device.queue.writeBuffer(camera_buffer, 0, camera_data);
    device.queue.writeBuffer(particle_buffer, 0, particle_data);

    const encoder = device.createCommandEncoder();
    const pass = encoder.beginRenderPass({
      colorAttachments: [{
        view: context.getCurrentTexture().createView(),
        clearValue: { r: 0.016, g: 0.027, b: 0.047, a: 1 },
        loadOp: "clear",
        storeOp: "store",
      }],
    });

    pass.setPipeline(pipeline);
    pass.setBindGroup(0, bind_group);
    pass.setVertexBuffer(0, particle_buffer);
    pass.draw(6, world.count);
    pass.end();
    device.queue.submit([encoder.finish()]);

    requestAnimationFrame(frame);
  }

  requestAnimationFrame(frame);
}

function setup_view_modes() {
  const buttons = [...document.querySelectorAll("#view-controls button")];
  const key = document.querySelector("#view-key");
  const descriptions = buttons.map((button) => {
    const description = document.createElement("span");
    description.textContent = button.dataset.description;
    return description;
  });

  key.replaceChildren(...descriptions);

  function select_mode(selected) {
    for (const [index, button] of buttons.entries()) {
      const active = button === selected;
      const label = button.textContent.replace(/^(?:✔ | {2})/, "");
      button.setAttribute("aria-pressed", String(active));
      button.textContent = `${active ? "✔ " : "  "}${label}`;
      descriptions[index].setAttribute("aria-hidden", String(!active));
    }
  }

  for (const button of buttons) {
    button.addEventListener("click", () => select_mode(button));
  }

  select_mode(
    buttons.find((button) => button.getAttribute("aria-pressed") === "true"),
  );
}

setup_view_modes();
main().catch(show_error);