# Reasoning
The changes only consolidate duplicated private logic. Catalog values, validation errors, color parsing, exports, and rendering behavior remain unchanged. No explicit refactoring TODOs were present; repeated renderer variants and commented configuration alternatives were left intact because they represent independent selectable presets.

# Executive summary
- Centralized server render-order construction and hex-color normalization.
- Reused one browser-side hex-color parser for materials and exhaust layers.
- Static review only; no code was executed.

# Updates

## file://./../../../gravitle/viz/server/main.py

### Share render-order and color-normalization logic
Add the helpers before `_load_materials`, then replace both loaders with these complete versions.

```python
def _render_order(config):
    return {
        name: index
        for index, name in enumerate(reversed(config.get("render_order", [])))
    }


def _normalize_color(color, field):
    if not isinstance(color, str) or not re.fullmatch(
        r"#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})",
        color,
    ):
        raise ValueError(f"{field} must be a #RGB or #RRGGBB color.")

    digits = color[1:].lower()
    if len(digits) == 3:
        digits = "".join(character * 2 for character in digits)

    return f"#{digits}"


def _load_materials(config):
    render_order = _render_order(config)
    link_priority = {
        name: index
        for index, name in enumerate(config.get("link_priority", [
            "core",
            "armor",
            "headlight",
            "booster",
            "iron",
            "copper",
        ]))
    }

    materials = [
        yaml.safe_load(path.read_text(encoding="utf-8"))
        for path in sorted((FRONT / "materials").glob("*.yml"))
    ]

    for material in materials:
        name = material["name"]
        material["render_order"] = render_order.get(f"particle/{name}", -1)
        material["link_render_order"] = render_order.get(f"link/{name}", -1)
        material["link_priority"] = link_priority.get(name, len(link_priority))

        settings = config.get(name) or {}
        if "color" not in settings:
            continue

        material["color"] = _normalize_color(
            settings["color"],
            f"{name}.color",
        )

    return materials


def _load_exhaust(config):
    defaults = {
        "exhaust_1": {
            "size": 0.9,
            "distance_1": 5.0,
            "distance_2": 1.0,
            "color": "#ffffaa",
        },
        "exhaust_2": {
            "size": 0.7,
            "distance_1": 7.0,
            "distance_2": 3.0,
            "color": "#ffaa00",
        },
    }
    distance_1_ratio = float(
        (config.get("exhaust") or {}).get("distance_1_ratio", 1.0)
    )
    if not 0 <= distance_1_ratio < float("inf"):
        raise ValueError(
            "exhaust.distance_1_ratio must be finite and non-negative."
        )

    render_order = _render_order(config)
    layers = set(defaults) | {
        name
        for name in config
        if re.fullmatch(r"exhaust_[1-9][0-9]*", name)
    }
    exhaust = {"distance_1_ratio": distance_1_ratio}

    for layer in sorted(layers, key=lambda name: int(name.split("_")[1])):
        settings = {
            **defaults.get(layer, {}),
            **(config.get(layer) or {}),
        }
        values = {}

        for name in ("size", "distance_1", "distance_2"):
            if name not in settings:
                raise ValueError(f"{layer}.{name} is required.")

            value = float(settings[name])
            if not 0 <= value < float("inf"):
                raise ValueError(
                    f"{layer}.{name} must be finite and non-negative."
                )
            values[name] = value

        maximum = (
            values["distance_1"] * distance_1_ratio
            + values["distance_2"]
        )
        if not maximum < float("inf"):
            raise ValueError(f"{layer} maximum distance must be finite.")

        values["color"] = _normalize_color(
            settings.get("color"),
            f"{layer}.color",
        )
        values["render_order"] = render_order.get(f"effect/{layer}", -2)
        exhaust[layer] = values

    return exhaust
```

## file://./../../../gravitle/viz/front/particle.js

### Share hex-color channel parsing
Add `parseHexColor` beside `materialColor`, then replace the following complete functions. `createParticles` remains unchanged between them.

````javascript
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
````

# Status
REVIEW