# Reasoning
Six full-screen `scene_main` entry points repeat identical `Surface` initialization. Centralizing that boilerplate simplifies the renderer variants without changing their entry points, pipeline detection, or output. No explicit refactoring TODOs were present; renderer-specific field math and configuration variants were left separate to avoid coupling independent renderers.

# Executive summary
- Added one shared full-screen `Surface` initializer.
- Replaced six duplicated entry-point bodies with equivalent delegating calls.
- Statically checked the affected call sites; no code was run and WGSL was not compiled.

# Updates

## file://./../../../gravitle/viz/front/main.wgsl

### Add the shared initializer after `quad_corner`
```wgsl
fn fullscreen_surface(vertex_index: u32) -> Surface {
    var output: Surface;
    output.position = vec4f(quad_corner(vertex_index), 0.0, 1.0);
    output.local = vec2f(0.0);
    output.color = vec3f(0.0);
    output.kind = 0u;
    output.link_half_size = vec2f(0.0);
    output.link_radius = 0.0;
    return output;
}
```

## file://./../../../gravitle/viz/front/render/002/fragment.wgsl

### Replace `scene_main`
```wgsl
@vertex
fn scene_main(
    @builtin(vertex_index) vertex_index: u32,
) -> Surface {
    return fullscreen_surface(vertex_index);
}
```

## file://./../../../gravitle/viz/front/render/004/fragment.wgsl

### Replace `scene_main`
```wgsl
@vertex
fn scene_main(
    @builtin(vertex_index) vertex_index: u32,
) -> Surface {
    return fullscreen_surface(vertex_index);
}
```

## file://./../../../gravitle/viz/front/render/005/fragment.wgsl

### Replace `scene_main`
```wgsl
@vertex
fn scene_main(
    @builtin(vertex_index) vertex_index: u32,
) -> Surface {
    return fullscreen_surface(vertex_index);
}
```

## file://./../../../gravitle/viz/front/render/011/vertex.wgsl

### Replace `scene_main`
```wgsl
@vertex
fn scene_main(
    @builtin(vertex_index) vertex_index: u32,
) -> Surface {
    return fullscreen_surface(vertex_index);
}
```

## file://./../../../gravitle/viz/front/render/030/fragment.wgsl

### Replace `scene_main`
```wgsl
@vertex
fn scene_main(
    @builtin(vertex_index) vertex_index: u32,
) -> Surface {
    return fullscreen_surface(vertex_index);
}
```

## file://./../../../gravitle/viz/front/render/031/fragment.wgsl

### Replace `scene_main`
```wgsl
@vertex
fn scene_main(
    @builtin(vertex_index) vertex_index: u32,
) -> Surface {
    return fullscreen_surface(vertex_index);
}
```

# Status
REVIEW