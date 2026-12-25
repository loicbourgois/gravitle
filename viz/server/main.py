from pathlib import Path

import yaml
from starlette.applications import Starlette
from starlette.responses import JSONResponse
from starlette.routing import Mount, Route
from starlette.staticfiles import StaticFiles
import re


ROOT = Path(__file__).resolve().parents[1]
FRONT = ROOT / "front"
SERVER = ROOT / "server"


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

        color = settings["color"]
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

        material["color"] = f"#{digits}"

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

        color = settings.get("color")
        if not isinstance(color, str) or not re.fullmatch(
            r"#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})",
            color,
        ):
            raise ValueError(
                f"{layer}.color must be a #RGB or #RRGGBB color."
            )

        digits = color[1:].lower()
        if len(digits) == 3:
            digits = "".join(character * 2 for character in digits)

        values["color"] = f"#{digits}"
        values["render_order"] = render_order.get(f"effect/{layer}", -2)
        exhaust[layer] = values

    return exhaust


def catalog(request):
    config = yaml.safe_load(
        (FRONT / "config.yml").read_text(encoding="utf-8")
    ) or {}
    defaults = config.get("default", {})

    renderers = [
        path.parent.name
        for path in sorted(
            (FRONT / "render").glob("[0-9][0-9][0-9]/fragment.wgsl")
        )
        if path.is_file()
    ]
    blueprints = [
        path.name
        for path in sorted((FRONT / "blueprint").iterdir())
        if path.is_dir()
        and (path / "shape.txt").is_file()
        and (path / "size.txt").is_file()
    ]

    default_renderer = str(defaults.get("renderer", "")).zfill(3)
    if default_renderer not in renderers:
        default_renderer = next(iter(renderers), "")

    requested_renderer = request.query_params.get("renderer")
    if (
        requested_renderer is not None
        and requested_renderer not in renderers
    ):
        return JSONResponse(
            {"error": "Unknown renderer."},
            status_code=404,
        )

    renderer = (
        requested_renderer
        if requested_renderer is not None
        else default_renderer
    )
    renderer_config_path = FRONT / "render" / renderer / "config.yml"
    renderer_config = {}
    if renderer and renderer_config_path.is_file():
        renderer_config = yaml.safe_load(
            renderer_config_path.read_text(encoding="utf-8")
        ) or {}

    # Front configuration overrides renderer defaults.
    config = {**renderer_config, **config}

    link_render_ratio = float(config.get("link_render_ratio", 0.7))
    particle_render_ratio = float(config.get("particle_render_ratio", 1.0))
    link_size = float(config.get("link_size", 10))
    parameters = {
        name: float(value)
        for name, value in config.items()
        if re.fullmatch(r"param_[1-9][0-9]*", name)
    }

    for name, value in (
        ("link_render_ratio", link_render_ratio),
        ("particle_render_ratio", particle_render_ratio),
    ):
        if not 0 <= value < float("inf"):
            raise ValueError(f"{name} must be finite and non-negative.")

    if not 0 < link_size < float("inf"):
        raise ValueError("link_size must be finite and positive.")

    for name, value in parameters.items():
        if not 0 < value < float("inf"):
            raise ValueError(f"{name} must be finite and positive.")

    exhaust = _load_exhaust(config)
    materials = _load_materials(config)
    blueprint = str(defaults.get("blueprint", "")).zfill(3)

    return JSONResponse({
        "renderers": renderers,
        "blueprints": blueprints,
        "materials": materials,
        "link_render_ratio": link_render_ratio,
        "particle_render_ratio": particle_render_ratio,
        "link_size": link_size,
        "parameters": parameters,
        "exhaust": exhaust,
        "default": {
            "blueprint": (
                blueprint
                if blueprint in blueprints
                else next(iter(blueprints), None)
            ),
            "renderer": default_renderer or None,
        },
    })


def version(request):
    paths = [
        *FRONT.rglob("*"),
        *SERVER.glob("*.py"),
        SERVER / "main.sh",
        SERVER / "requirements.txt",
        ROOT / "docker-compose.yml",
    ]
    state = []

    for path in sorted(paths):
        try:
            if not path.is_file():
                continue
            metadata = path.stat()
        except FileNotFoundError:
            continue

        state.append([
            path.relative_to(ROOT).as_posix(),
            metadata.st_mtime_ns,
            metadata.st_size,
        ])

    return JSONResponse(state, headers={"Cache-Control": "no-store"})


app = Starlette(routes=[
    Route("/api/catalog", catalog),
    Route("/api/version", version),
    Mount("/", app=StaticFiles(directory=FRONT, html=True)),
])