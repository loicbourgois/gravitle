import {
  createBoosterExhaust,
  createParticles,
  particleLayout,
} from "./particle.js";
import { createLinks, linkLayout } from "./link.js";

export async function createPreview(commonShader, report) {
  if (!navigator.gpu) {
    throw new Error("WebGPU requires a supported browser and secure context.");
  }

  const adapter = await navigator.gpu.requestAdapter();
  if (!adapter) {
    throw new Error("No WebGPU adapter is available.");
  }

  const device = await adapter.requestDevice();
  device.lost.then(info => {
    report("WebGPU", new Error(`Device lost: ${info.message}`));
  });

  const canvas = document.getElementById("canvas");
  const fps = document.getElementById("fps");
  const context = canvas.getContext("webgpu");
  if (!context) {
    throw new Error("Cannot create a WebGPU canvas context.");
  }

  const format = navigator.gpu.getPreferredCanvasFormat();
  context.configure({ device, format, alphaMode: "opaque" });

  const cameraBuffer = device.createBuffer({
    size: 32,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });
  const bindGroupLayout = device.createBindGroupLayout({
    entries: [
      {
        binding: 0,
        visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT,
        buffer: { type: "uniform" },
      },
      {
        binding: 1,
        visibility: GPUShaderStage.FRAGMENT,
        buffer: { type: "read-only-storage" },
      },
      {
        binding: 2,
        visibility: GPUShaderStage.FRAGMENT,
        buffer: { type: "read-only-storage" },
      },
    ],
  });
  const pipelineLayout = device.createPipelineLayout({
    bindGroupLayouts: [bindGroupLayout],
  });
  const debugModule = device.createShaderModule({ code: commonShader });
  const debugPipeline = await device.createRenderPipelineAsync({
    layout: pipelineLayout,
    vertex: {
      module: debugModule,
      entryPoint: "debug_vertex",
    },
    fragment: {
      module: debugModule,
      entryPoint: "debug_fragment",
      targets: [{ format }],
    },
    primitive: { topology: "triangle-list" },
  });

  let geometry;
  let pipelines;
  let bindGroup;
  let shapeDebug = false;
  let frameCount = 0;
  let frameStarted = performance.now();

  function draw(time) {
    if (geometry && pipelines) {
      geometry.particles.animate();
    }

    const encoder = device.createCommandEncoder();
    const pass = encoder.beginRenderPass({
      colorAttachments: [{
        view: context.getCurrentTexture().createView(),
        clearValue: { r: 0.04, g: 0.04, b: 0.04, a: 1 },
        loadOp: "clear",
        storeOp: "store",
      }],
    });

    if (geometry && pipelines) {
      const scale = 0.9 * Math.min(
        canvas.width / geometry.width,
        canvas.height / geometry.height,
      );
      const cameraData = new Float32Array([
        canvas.width,
        canvas.height,
        scale,
        0,
        time,
        0,
        0,
        0,
      ]);
      new Uint32Array(cameraData.buffer)[3] = geometry.links.count;
      device.queue.writeBuffer(cameraBuffer, 0, cameraData);

      pass.setBindGroup(0, bindGroup);

      if (pipelines.scene) {
        pass.setPipeline(pipelines.scene);
        pass.draw(6);
      } else {
        const instances = ["links", "particles"].flatMap(kind =>
          geometry[kind].renderOrders.map((order, index) => ({
            kind,
            order,
            index,
          })),
        );
        instances.sort((a, b) => a.order - b.order);

        for (const instance of instances) {
          pass.setPipeline(pipelines[instance.kind]);
          pass.setVertexBuffer(0, geometry[instance.kind].buffer);
          pass.draw(6, 1, 0, instance.index);
        }
      }

      if (shapeDebug) {
        pass.setPipeline(debugPipeline);
        pass.draw(6);
      }
    }

    pass.end();
    device.queue.submit([encoder.finish()]);
  }

  function renderFrame(now) {
    draw(now / 1000);
    frameCount += 1;

    const elapsed = now - frameStarted;
    if (elapsed >= 1000) {
      fps.textContent = `${Math.round(frameCount * 1000 / elapsed)} fps`;
      frameCount = 0;
      frameStarted = now;
    }

    requestAnimationFrame(renderFrame);
  }

  function resize() {
    const rectangle = canvas.getBoundingClientRect();
    const limit = device.limits.maxTextureDimension2D;
    const ratio = Math.min(
      window.devicePixelRatio || 1,
      limit / Math.max(1, rectangle.width),
      limit / Math.max(1, rectangle.height),
    );

    canvas.width = Math.max(1, Math.floor(rectangle.width * ratio));
    canvas.height = Math.max(1, Math.floor(rectangle.height * ratio));
  }

  const debugButton = document.getElementById("shape-debug");
  debugButton.addEventListener("click", () => {
    shapeDebug = !shapeDebug;
    debugButton.setAttribute("aria-pressed", String(shapeDebug));
  });

  new ResizeObserver(resize).observe(canvas);
  window.addEventListener("resize", resize);
  resize();
  requestAnimationFrame(renderFrame);

  return {
    device,
    format,
    pipelineLayout,

    setGeometry(next) {
      const nextBindGroup = device.createBindGroup({
        layout: bindGroupLayout,
        entries: [
          {
            binding: 0,
            resource: { buffer: cameraBuffer },
          },
          {
            binding: 1,
            resource: { buffer: next.particles.buffer },
          },
          {
            binding: 2,
            resource: { buffer: next.links.buffer },
          },
        ],
      });

      geometry?.particles.buffer.destroy();
      geometry?.links.buffer.destroy();
      geometry = next;
      bindGroup = nextBindGroup;
    },

    setPipelines(next) {
      pipelines = next;
    },
  };
}

function calculateHeadlightDirection(particle, index, scene) {
  let x = 0;
  let y = 0;

  for (const link of scene.links) {
    let neighbor;

    if (link.a === index) {
      neighbor = scene.particles[link.b];
    } else if (link.b === index) {
      neighbor = scene.particles[link.a];
    } else {
      continue;
    }

    const dx = particle.x - neighbor.x;
    const dy = particle.y - neighbor.y;
    const length = Math.hypot(dx, dy);

    if (length > 0) {
      x += dx / length;
      y += dy / length;
    }
  }

  const length = Math.hypot(x, y);

  return length > 1e-6
    ? { x: x / length, y: y / length }
    : { x: 0, y: 0 };
}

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


export async function createRendererPipelines(
  preview,
  resources,
  source,
  catalog,
) {
  const { device, format, pipelineLayout } = preview;
  const { commonShader, particleShader, linkShader } = resources;
  const parameterShader = Object.entries(catalog.parameters ?? {})
    .map(([name, value]) => `const ${name}: f32 = ${value};`)
    .join("\n");
  const configuredShader =
    `const link_render_ratio: f32 = ${catalog.link_render_ratio};\n` +
    `const particle_render_ratio: f32 = ${catalog.particle_render_ratio};\n` +
    `${parameterShader}\n` +
    commonShader;
  const fullScene = /@vertex\s+fn\s+scene_main\s*\(/.test(source);
  const variants = fullScene
    ? [{
      name: "scene",
      vertexSource: "",
      entryPoint: "scene_main",
      buffers: [],
    }]
    : [
      {
        name: "particles",
        vertexSource: particleShader,
        entryPoint: "particle_main",
        buffers: [particleLayout],
      },
      {
        name: "links",
        vertexSource: linkShader,
        entryPoint: "link_main",
        buffers: [linkLayout],
      },
    ];

  const pipelines = await Promise.all(
    variants.map(async ({ name, vertexSource, entryPoint, buffers }) => {
      const module = device.createShaderModule({
        code: `${configuredShader}\n${vertexSource}\n${source}`,
      });
      const information = await module.getCompilationInfo();
      const failures = information.messages.filter(
        message => message.type === "error",
      );

      if (failures.length > 0) {
        throw new Error(
          failures.map(message => message.message).join("\n"),
        );
      }

      const pipeline = await device.createRenderPipelineAsync({
        layout: pipelineLayout,
        vertex: {
          module,
          entryPoint,
          buffers,
        },
        fragment: {
          module,
          entryPoint: "fragment_main",
          targets: [{ format }],
        },
        primitive: { topology: "triangle-list" },
      });

      return [name, pipeline];
    }),
  );

  return Object.fromEntries(pipelines);
}