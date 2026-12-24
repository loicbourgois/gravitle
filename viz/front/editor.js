import { translateBlueprint } from "./blueprint_transformer.js";
import {
  createGeometry,
  createRendererPipelines,
} from "./graphics.js";

function createPicker(container, names, select) {
  container.innerHTML = names.map(() => `
    <button type="button" aria-pressed="false"></button>
  `).join("");

  names.forEach((name, index) => {
    const button = container.children[index];
    button.textContent = name;
    button.dataset.name = name;
    button.addEventListener("click", () => select(name));
  });
}

function markPicker(container, name) {
  for (const button of container.children) {
    button.setAttribute(
      "aria-pressed",
      String(button.dataset.name === name),
    );
  }
}

export function setupRendererEditor(
  preview,
  resources,
  applyCatalog,
  { read, report },
) {
  const { catalog } = resources;
  const editor = document.getElementById("renderer");
  const picker = document.getElementById("renderers");
  const controls = document.createElement("div");
  controls.id = "renderer-parameters";
  document.getElementById("view-controls").append(controls);

  let rendererCatalog = catalog;
  let shaderRevision = 0;
  let rendererSelection = 0;

  async function compileRenderer() {
    const revision = ++shaderRevision;
    const source = editor.value;
    const nextCatalog = rendererCatalog;

    try {
      const pipelines = await createRendererPipelines(
        preview,
        resources,
        source,
        nextCatalog,
      );

      if (revision !== shaderRevision) {
        return;
      }

      applyCatalog(nextCatalog);
      preview.setPipelines(pipelines);
      report("Renderer");
    } catch (error) {
      if (revision === shaderRevision) {
        report("Renderer", error);
      }
    }
  }

  function renderParameters() {
    controls.replaceChildren();

    const exhaustValues = Object.fromEntries(
      Object.entries(rendererCatalog.exhaust).flatMap(([layer, settings]) =>
        Object.entries(settings).map(([name, value]) => [
          `${layer}.${name}`,
          value,
        ]),
      ),
    );
    const values = {
      ...exhaustValues,
      link_render_ratio: rendererCatalog.link_render_ratio,
      particle_render_ratio: rendererCatalog.particle_render_ratio,
      ...rendererCatalog.parameters,
    };

    for (const [name, value] of Object.entries(values)) {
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

        input.addEventListener("input", () => {
          rendererSelection += 1;
          rendererCatalog = {
            ...rendererCatalog,
            exhaust: {
              ...rendererCatalog.exhaust,
              [exhaustLayer]: {
                ...rendererCatalog.exhaust[exhaustLayer],
                color: input.value,
              },
            },
          };

          report("Parameters");
          void compileRenderer();
        });

        controls.append(control);
        continue;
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

      label.id = `renderer-${name}-label`;
      label.textContent = name;

      input.id = `renderer-${name}`;
      input.min = allowZero ? "0" : String(Number.MIN_VALUE);
      input.value = String(value);
      label.htmlFor = input.id;

      slider.setAttribute("aria-labelledby", label.id);

      let currentValue = value;
      let windowMinimum = 0;
      let windowMaximum = 1;

      function setWindow(minimum, maximum) {
        const span = maximum - minimum;
        const start = Math.max(
          allowZero ? 0 : Number.MIN_VALUE,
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

        windowMinimum = start;
        windowMaximum = end;
        slider.min = String(start);
        slider.max = String(end);
        slider.value = String(currentValue);
        slider.title = `${start} – ${end}`;
      }

      function updateParameter() {
        const nextValue = input.valueAsNumber;
        let valid = Number.isFinite(nextValue) &&
          (allowZero ? nextValue >= 0 : nextValue > 0);
        let message = valid
          ? ""
          : `${name} must be finite and ${
            allowZero ? "non-negative" : "positive"
          }.`;

        if (valid && isExhaust && exhaustField !== "size") {
          const settings = rendererCatalog.exhaust[exhaustLayer];
          const otherDistance = exhaustField === "distance_1"
            ? settings.distance_2
            : settings.distance_1;

          if (!Number.isFinite(nextValue + otherDistance)) {
            valid = false;
            message = `${exhaustLayer} maximum distance must be finite.`;
          }
        }

        input.setCustomValidity(message);

        if (!valid) {
          report("Parameters", new Error(message));
          return;
        }

        currentValue = nextValue;

        if (nextValue < windowMinimum || nextValue > windowMaximum) {
          setWindow(
            nextValue / 2,
            nextValue > 0 ? nextValue * 1.5 : 1,
          );
        }

        slider.value = String(nextValue);
        report("Parameters");
        rendererSelection += 1;

        if (isExhaust) {
          rendererCatalog = {
            ...rendererCatalog,
            exhaust: {
              ...rendererCatalog.exhaust,
              [exhaustLayer]: {
                ...rendererCatalog.exhaust[exhaustLayer],
                [exhaustField]: nextValue,
              },
            },
          };
        } else if (isRatio) {
          rendererCatalog = {
            ...rendererCatalog,
            [name]: nextValue,
          };
        } else {
          rendererCatalog = {
            ...rendererCatalog,
            parameters: {
              ...rendererCatalog.parameters,
              [name]: nextValue,
            },
          };
        }

        void compileRenderer();
      }

      function bindButtons(group, entries) {
        entries.forEach(([description, action], index) => {
          const button = group.children[index];
          button.setAttribute("aria-label", `${name}: ${description}`);
          button.addEventListener("click", action);
        });
      }

      function changeWindow(scale, movement) {
        const span = windowMaximum - windowMinimum;
        const center = windowMinimum + span * (0.5 + movement);

        setWindow(
          center - span * scale / 2,
          center + span * scale / 2,
        );
      }

      bindButtons(valueButtons, [
        ["multiply by 1.10", 1.1],
        ["multiply by 1.01", 1.01],
        ["divide by 1.10", 1 / 1.1],
        ["divide by 1.01", 1 / 1.01],
      ].map(([description, factor]) => [
        description,
        () => {
          input.value = String(input.valueAsNumber * factor);
          updateParameter();
        },
      ]));

      bindButtons(windowButtons, [
        ["zoom slider window in", () => changeWindow(1 / 1.1, 0)],
        ["zoom slider window out", () => changeWindow(1.1, 0)],
        ["move slider window left", () => changeWindow(1, -0.1)],
        ["move slider window right", () => changeWindow(1, 0.1)],
      ]);

      input.addEventListener("input", updateParameter);
      slider.addEventListener("input", () => {
        input.value = slider.value;
        updateParameter();
      });

      setWindow(value / 2, value > 0 ? value * 1.5 : 1);
      controls.append(control);
    }
  }

  async function selectRenderer(name) {
    const selection = ++rendererSelection;
    shaderRevision += 1;

    try {
      const encodedName = encodeURIComponent(name);
      const [source, nextCatalog] = await Promise.all([
        read(`render/${encodedName}/fragment.wgsl`),
        read(`api/catalog?renderer=${encodedName}`).then(JSON.parse),
      ]);

      if (selection !== rendererSelection) {
        return;
      }

      rendererCatalog = nextCatalog;
      editor.value = source;
      renderParameters();
      report("Parameters");
      markPicker(picker, name);
      await compileRenderer();
    } catch (error) {
      if (selection === rendererSelection) {
        report("Renderer", error);
      }
    }
  }

  editor.addEventListener("input", () => {
    rendererSelection += 1;
    void compileRenderer();
  });

  createPicker(picker, catalog.renderers, selectRenderer);
  return selectRenderer;
}

export function setupBlueprintEditor(preview, catalog, { read, report }) {
  const shapeEditor = document.getElementById("blueprint-shape");
  const sizeEditor = document.getElementById("blueprint-size");
  const picker = document.getElementById("blueprints");
  const boosterButton = document.getElementById("boosters");
  let blueprintSelection = 0;
  let boostersFiring = true;
  let hasBlueprint = false;

  function updateBlueprint() {
    try {
      const text =
        `[shape]\n${shapeEditor.value.trimEnd()}\n` +
        `[size]\n${sizeEditor.value.trimEnd()}\n`;
      const scene = translateBlueprint(
        text,
        catalog.materials,
        catalog.link_render_ratio,
        catalog.particle_render_ratio,
        catalog.link_size,
      );

      preview.setGeometry(
        createGeometry(preview.device, scene, catalog, boostersFiring),
      );
      report("Blueprint");
    } catch (error) {
      report("Blueprint", error);
    }
  }

  async function selectBlueprint(name) {
    const selection = ++blueprintSelection;

    try {
      const base = `blueprint/${encodeURIComponent(name)}`;
      const [shape, size] = await Promise.all([
        read(`${base}/shape.txt`),
        read(`${base}/size.txt`),
      ]);

      if (selection !== blueprintSelection) {
        return;
      }

      shapeEditor.value = shape;
      sizeEditor.value = size;
      hasBlueprint = true;
      markPicker(picker, name);
      updateBlueprint();
    } catch (error) {
      if (selection === blueprintSelection) {
        report("Blueprint", error);
      }
    }
  }

  boosterButton.addEventListener("click", () => {
    boostersFiring = !boostersFiring;
    boosterButton.setAttribute("aria-pressed", String(boostersFiring));

    if (hasBlueprint) {
      updateBlueprint();
    }
  });

  for (const editor of [shapeEditor, sizeEditor]) {
    editor.addEventListener("input", () => {
      blueprintSelection += 1;
      hasBlueprint = true;
      updateBlueprint();
    });
  }

  createPicker(picker, catalog.blueprints, selectBlueprint);

  return {
    selectBlueprint,

    setCatalog(nextCatalog) {
      catalog = nextCatalog;
      if (hasBlueprint) {
        updateBlueprint();
      }
    },
  };
}