import { createPreview } from "./graphics.js";
import {
  setupBlueprintEditor,
  setupRendererEditor,
} from "./editor.js";

const status = document.getElementById("status");
const errors = new Map();

function report(area, error) {
  if (error) {
    errors.set(area, `${area}: ${error.message ?? String(error)}`);
  } else {
    errors.delete(area);
  }

  status.textContent = [...errors.values()].join("\n") || "Ready";
  status.dataset.error = String(errors.size > 0);
}

async function read(path, { optional = false } = {}) {
  const response = await fetch(path, { cache: "no-store" });

  if (optional && response.status === 404) {
    return "";
  }

  if (!response.ok) {
    throw new Error(`${path}: HTTP ${response.status}`);
  }

  return response.text();
}

async function watchFiles() {
  let previous;

  while (true) {
    try {
      const current = await read("api/version");
      if (previous !== undefined && previous !== current) {
        location.reload();
        return;
      }
      previous = current;
    } catch {
      // Retry while the development server restarts.
    }

    await new Promise(resolve => setTimeout(resolve, 1000));
  }
}

async function loadResources() {
  const [catalog, commonShader, particleShader, linkShader, debugShader] =
    await Promise.all([
      read("api/catalog").then(JSON.parse),
      read("main.wgsl"),
      read("particle.wgsl"),
      read("link.wgsl"),
      read("debug.wgsl"),
    ]);

  if (!catalog.renderers.length || !catalog.blueprints.length) {
    throw new Error("At least one renderer and blueprint are required.");
  }

  return {
    catalog,
    commonShader,
    particleShader,
    linkShader,
    debugShader,
  };
}

async function main() {
  const resources = await loadResources();
  const services = { read, report };
  const debugSource = `${resources.commonShader}\n${resources.debugShader}`;
  const preview = await createPreview(debugSource, report);
  const blueprintEditor = setupBlueprintEditor(
    preview,
    resources.catalog,
    services,
  );
  const selectRenderer = setupRendererEditor(
    preview,
    resources,
    blueprintEditor.setCatalog,
    services,
  );

  await Promise.all([
    selectRenderer(resources.catalog.default.renderer),
    blueprintEditor.selectBlueprint(resources.catalog.default.blueprint),
  ]);
}

void watchFiles();
void main().catch(error => report("Initialization", error));