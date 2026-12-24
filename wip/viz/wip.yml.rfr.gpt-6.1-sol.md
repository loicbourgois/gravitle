# Reasoning
Material and exhaust loaders duplicate color validation and normalization. A shared private helper keeps those rules consistent while preserving accepted inputs and error messages.

# Executive summary
- Centralized color validation and shorthand expansion.
- Preserved loader interfaces, defaults, and validation order.
- No refactoring TODOs were present in the supplied files.
- Verification: static review only; code was not run.

# Updates

## file://./../../../gravitle/viz/server/main.py

### Add `_normalize_color` before `_load_materials` and replace both loaders

````python
def _normalize_color(color, name):
    if not isinstance(color, str) or not re.fullmatch(
        r"#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})",
        color,
    ):
        raise ValueError(
            f"{name}.color must be a #RGB or #RRGGBB color."
        )

    digits = color[1:].lower()
    if len(digits) == 3:
        digits = "".join(character * 2 for character in digits)

    return f"#{digits}"


def _load_materials(config):
    render_order = {
        name: index
        for index, name in enumerate(reversed(config.get("render_order", [])))
    }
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

        material["color"] = _normalize_color(settings["color"], name)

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

    render_order = {
        name: index
        for index, name in enumerate(reversed(config.get("render_order", [])))
    }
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

        values["color"] = _normalize_color(settings.get("color"), layer)
        values["render_order"] = render_order.get(f"effect/{layer}", -2)
        exhaust[layer] = values

    return exhaust
````

# Status
REVIEW