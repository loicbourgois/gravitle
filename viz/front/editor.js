import { translateBlueprint } from "./blueprint_transformer.js";
import {
  createGeometry,
  createRendererPipelines,
} from "./graphics.js";

function createPicker(container, names, select) {
  container.innerHTML = names.map(() => `
    <button type="button" aria-pressed="false"></button>
  `).join("");

  for (const [index, name] of names.entries()) {
    const button = container.children[index];
    button.textContent = name;
    button.dataset.name = name;
    button.addEventListener("click", select.bind(null, name));
  }
}

function markPicker(container, name) {
  for (const button of container.children) {
    button.setAttribute(
      "aria-pressed",
      String(button.dataset.name === name),
    );
  }
}

async function compileRenderer(state) {
  const revision = ++state.shaderRevision;
  const source = state.editor.value;
  const nextCatalog = state.catalog;

  try {
    const pipelines = await createRendererPipelines(
      state.preview,
      state.resources,
      source,
      nextCatalog,
    );

    if (revision !== state.shaderRevision) {
      return;
    }

    state.applyCatalog(nextCatalog);
    state.preview.setPipelines(pipelines);
    state.report("Renderer");
  } catch (error) {
    if (revision === state.shaderRevision) {
      state.report("Renderer", error);
    }
  }
}

function updateRendererParameter(state, name, value) {
  const [exhaustLayer, exhaustField] = name.split(".");
  const isRatio =
    name === "link_render_ratio" ||
    name === "particle_render_ratio";

  state.rendererSelection += 1;

  if (name === "exhaust.distance_1_ratio") {
    state.catalog = {
      ...state.catalog,
      exhaust: {
        ...state.catalog.exhaust,
        distance_1_ratio: value,
      },
    };
  } else if (exhaustField !== undefined) {
    state.catalog = {
      ...state.catalog,
      exhaust: {
        ...state.catalog.exhaust,
        [exhaustLayer]: {
          ...state.catalog.exhaust[exhaustLayer],
          [exhaustField]: value,
        },
      },
    };
  } else if (isRatio) {
    state.catalog = {
      ...state.catalog,
      [name]: value,
    };
  } else {
    state.catalog = {
      ...state.catalog,
      parameters: {
        ...state.catalog.parameters,
        [name]: value,
      },
    };
  }

  state.report("Parameters");
  void compileRenderer(state);
}

function setParameterWindow(parameter, minimum, maximum) {
  const span = maximum - minimum;
  const start = Math.max(
    parameter.allowZero ? 0 : Number.MIN_VALUE,
    minimum,
  );
  const end = start + span;

  if (
    !Number.isFinite(start) ||
    !Number.isFinite(end) ||
    end <= start
  ) {
    return;
  }

  parameter.windowMinimum = start;
  parameter.windowMaximum = end;
  parameter.slider.min = String(start);
  parameter.slider.max = String(end);
  parameter.slider.value = String(parameter.currentValue);
  parameter.slider.title = `${start} – ${end}`;
}

function updateParameter(parameter) {
  const {
    renderer,
    name,
    isExhaust,
    exhaustLayer,
    exhaustField,
    allowZero,
    input,
    slider,
  } = parameter;
  const nextValue = input.valueAsNumber;
  let valid = Number.isFinite(nextValue) &&
    (allowZero ? nextValue >= 0 : nextValue > 0);
  let message = valid
    ? ""
    : `${name} must be finite and ${
      allowZero ? "non-negative" : "positive"
    }.`;

  if (
    valid &&
    isExhaust &&
    ["distance_1", "distance_2", "distance_1_ratio"].includes(exhaustField)
  ) {
    const {
      distance_1_ratio = 1,
      ...layers
    } = renderer.catalog.exhaust;
    const ratio = exhaustField === "distance_1_ratio"
      ? nextValue
      : distance_1_ratio;
    const affectedLayers = exhaustField === "distance_1_ratio"
      ? Object.entries(layers)
      : [[exhaustLayer, layers[exhaustLayer]]];

    for (const [layer, settings] of affectedLayers) {
      const distance1 = exhaustField === "distance_1"
        ? nextValue
        : settings.distance_1;
      const distance2 = exhaustField === "distance_2"
        ? nextValue
        : settings.distance_2;

      if (!Number.isFinite(distance1 * ratio + distance2)) {
        valid = false;
        message = `${layer} maximum distance must be finite.`;
        break;
      }
    }
  }

  input.setCustomValidity(message);

  if (!valid) {
    renderer.report("Parameters", new Error(message));
    return;
  }

  parameter.currentValue = nextValue;

  if (
    nextValue < parameter.windowMinimum ||
    nextValue > parameter.windowMaximum
  ) {
    setParameterWindow(
      parameter,
      nextValue / 2,
      nextValue > 0 ? nextValue * 1.5 : 1,
    );
  }

  slider.value = String(nextValue);
  updateRendererParameter(renderer, name, nextValue);
}

function multiplyParameter(parameter, factor) {
  parameter.input.value = String(
    parameter.input.valueAsNumber * factor,
  );
  updateParameter(parameter);
}

function changeParameterWindow(parameter, scale, movement) {
  const span = parameter.windowMaximum - parameter.windowMinimum;
  const center = parameter.windowMinimum + span * (0.5 + movement);

  setParameterWindow(
    parameter,
    center - span * scale / 2,
    center + span * scale / 2,
  );
}

function updateParameterFromSlider(parameter) {
  parameter.input.value = parameter.slider.value;
  updateParameter(parameter);
}

function updateColorParameter(state, name, input) {
  updateRendererParameter(state, name, input.value);
}

function bindButtons(group, name, entries) {
  for (const [index, [description, action]] of entries.entries()) {
    const button = group.children[index];
    button.setAttribute("aria-label", `${name}: ${description}`);
    button.addEventListener("click", action);
  }
}

function createRendererParameter(state, name, value) {
  const isRatio =
    name === "link_render_ratio" ||
    name === "particle_render_ratio";
  const [exhaustLayer, exhaustField] = name.split(".");
  const isExhaust = exhaustField !== undefined;
  const allowZero = isRatio || isExhaust;
  const control = document.createElement("div");
  control.className = "renderer-parameter";

  if (isExhaust && exhaustField === "color") {
    control.innerHTML = `
      <label></label>
      <input type="color">
    `;

    const label = control.querySelector("label");
    const input = control.querySelector("input");

    input.id = `renderer-${name}`;
    input.value = value;
    label.htmlFor = input.id;
    label.textContent = name;

    input.addEventListener(
      "input",
      updateColorParameter.bind(null, state, name, input),
    );

    return control;
  }

  control.innerHTML = `
    <label></label>
    <div class="parameter-inputs">
      <div class="parameter-buttons">
        <button type="button">++</button>
        <button type="button">+</button>
        <button type="button">--</button>
        <button type="button">-</button>
      </div>
      <input type="number" step="any">
    </div>
    <div class="parameter-inputs">
      <div class="parameter-buttons">
        <button type="button">++</button>
        <button type="button">--</button>
        <button type="button">&lt;-</button>
        <button type="button">-&gt;</button>
      </div>
      <input type="range" step="any">
    </div>
  `;

  const label = control.querySelector("label");
  const [input, slider] = control.querySelectorAll("input");
  const [valueButtons, windowButtons] =
    control.querySelectorAll(".parameter-buttons");
  const parameter = {
    renderer: state,
    name,
    exhaustLayer,
    exhaustField,
    isExhaust,
    allowZero,
    input,
    slider,
    currentValue: value,
    windowMinimum: 0,
    windowMaximum: 1,
  };

  label.id = `renderer-${name}-label`;
  label.textContent = name;

  input.id = `renderer-${name}`;
  input.min = allowZero ? "0" : String(Number.MIN_VALUE);
  input.value = String(value);
  label.htmlFor = input.id;

  slider.setAttribute("aria-labelledby", label.id);

  bindButtons(valueButtons, name, [
    [
      "multiply by 1.10",
      multiplyParameter.bind(null, parameter, 1.1),
    ],
    [
      "multiply by 1.01",
      multiplyParameter.bind(null, parameter, 1.01),
    ],
    [
      "divide by 1.10",
      multiplyParameter.bind(null, parameter, 1 / 1.1),
    ],
    [
      "divide by 1.01",
      multiplyParameter.bind(null, parameter, 1 / 1.01),
    ],
  ]);

  bindButtons(windowButtons, name, [
    [
      "zoom slider window in",
      changeParameterWindow.bind(null, parameter, 1 / 1.1, 0),
    ],
    [
      "zoom slider window out",
      changeParameterWindow.bind(null, parameter, 1.1, 0),
    ],
    [
      "move slider window left",
      changeParameterWindow.bind(null, parameter, 1, -0.1),
    ],
    [
      "move slider window right",
      changeParameterWindow.bind(null, parameter, 1, 0.1),
    ],
  ]);

  input.addEventListener(
    "input",
    updateParameter.bind(null, parameter),
  );
  slider.addEventListener(
    "input",
    updateParameterFromSlider.bind(null, parameter),
  );

  setParameterWindow(parameter, value / 2, value > 0 ? value * 1.5 : 1);
  return control;
}

function renderParameters(state) {
  state.controls.replaceChildren();

  const {
    distance_1_ratio = 1,
    ...layers
  } = state.catalog.exhaust;
  const exhaustValues = Object.fromEntries(
    Object.entries(layers).flatMap(([layer, settings]) =>
      Object.entries(settings)
        .filter(([name]) => name !== "render_order")
        .map(([name, value]) => [
          `${layer}.${name}`,
          value,
        ]),
    ),
  );
  const values = {
    "exhaust.distance_1_ratio": distance_1_ratio,
    ...exhaustValues,
    link_render_ratio: state.catalog.link_render_ratio,
    particle_render_ratio: state.catalog.particle_render_ratio,
    ...state.catalog.parameters,
  };

  for (const [name, value] of Object.entries(values)) {
    state.controls.append(createRendererParameter(state, name, value));
  }
}

async function selectRenderer(state, name) {
  const selection = ++state.rendererSelection;
  state.shaderRevision += 1;

  try {
    const encodedName = encodeURIComponent(name);
    const [fragmentSource, vertexSource, nextCatalog] = await Promise.all([
      state.read(`render/${encodedName}/fragment.wgsl`),
      state.read(`render/${encodedName}/vertex.wgsl`, { optional: true }),
      state.read(`api/catalog?renderer=${encodedName}`).then(JSON.parse),
    ]);

    if (selection !== state.rendererSelection) {
      return;
    }

    state.catalog = nextCatalog;
    state.editor.value = [vertexSource, fragmentSource]
      .filter(Boolean)
      .join("\n\n");
    renderParameters(state);
    state.report("Parameters");
    markPicker(state.picker, name);
    await compileRenderer(state);
  } catch (error) {
    if (selection === state.rendererSelection) {
      state.report("Renderer", error);
    }
  }
}

function handleRendererInput(state) {
  state.rendererSelection += 1;
  void compileRenderer(state);
}

export function setupRendererEditor(
  preview,
  resources,
  applyCatalog,
  { read, report },
) {
  const controls = document.createElement("div");
  controls.id = "renderer-parameters";
  document.getElementById("view-controls").append(controls);

  const state = {
    preview,
    resources,
    applyCatalog,
    read,
    report,
    controls,
    editor: document.getElementById("renderer"),
    picker: document.getElementById("renderers"),
    catalog: resources.catalog,
    shaderRevision: 0,
    rendererSelection: 0,
  };
  const select = selectRenderer.bind(null, state);

  state.editor.addEventListener(
    "input",
    handleRendererInput.bind(null, state),
  );

  createPicker(state.picker, state.catalog.renderers, select);
  return select;
}

function updateBlueprint(state) {
  try {
    const text =
      `[shape]\n${state.shapeEditor.value.trimEnd()}\n` +
      `[size]\n${state.sizeEditor.value.trimEnd()}\n`;
    const scene = translateBlueprint(
      text,
      state.catalog.materials,
      state.catalog.link_render_ratio,
      state.catalog.particle_render_ratio,
      state.catalog.link_size,
    );

    state.preview.setGeometry(
      createGeometry(
        state.preview.device,
        scene,
        state.catalog,
        state.boostersFiring,
      ),
    );
    state.report("Blueprint");
  } catch (error) {
    state.report("Blueprint", error);
  }
}

async function selectBlueprint(state, name) {
  const selection = ++state.blueprintSelection;

  try {
    const base = `blueprint/${encodeURIComponent(name)}`;
    const [shape, size] = await Promise.all([
      state.read(`${base}/shape.txt`),
      state.read(`${base}/size.txt`),
    ]);

    if (selection !== state.blueprintSelection) {
      return;
    }

    state.shapeEditor.value = shape;
    state.sizeEditor.value = size;
    state.hasBlueprint = true;
    markPicker(state.picker, name);
    updateBlueprint(state);
  } catch (error) {
    if (selection === state.blueprintSelection) {
      state.report("Blueprint", error);
    }
  }
}

function toggleBoosters(state) {
  state.boostersFiring = !state.boostersFiring;
  state.boosterButton.setAttribute(
    "aria-pressed",
    String(state.boostersFiring),
  );

  if (state.hasBlueprint) {
    updateBlueprint(state);
  }
}

function handleBlueprintInput(state) {
  state.blueprintSelection += 1;
  state.hasBlueprint = true;
  updateBlueprint(state);
}

function setBlueprintCatalog(state, nextCatalog) {
  state.catalog = nextCatalog;

  if (state.hasBlueprint) {
    updateBlueprint(state);
  }
}

export function setupBlueprintEditor(preview, catalog, { read, report }) {
  const state = {
    preview,
    catalog,
    read,
    report,
    shapeEditor: document.getElementById("blueprint-shape"),
    sizeEditor: document.getElementById("blueprint-size"),
    picker: document.getElementById("blueprints"),
    boosterButton: document.getElementById("boosters"),
    blueprintSelection: 0,
    boostersFiring: true,
    hasBlueprint: false,
  };
  const select = selectBlueprint.bind(null, state);

  state.boosterButton.addEventListener(
    "click",
    toggleBoosters.bind(null, state),
  );

  for (const editor of [state.shapeEditor, state.sizeEditor]) {
    editor.addEventListener(
      "input",
      handleBlueprintInput.bind(null, state),
    );
  }

  createPicker(state.picker, catalog.blueprints, select);

  return {
    selectBlueprint: select,
    setCatalog: setBlueprintCatalog.bind(null, state),
  };
}