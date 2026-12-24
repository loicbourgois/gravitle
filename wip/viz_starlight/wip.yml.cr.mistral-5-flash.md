# Reasoning
The supplied files are insufficient to implement animated booster exhaust without inventing interfaces. `config.yml` declares randomized exhaust distances, but `fragment.wgsl` only renders existing `scene_particles` and `scene_links`; it contains no exhaust construction, booster direction/activation handling, or frame-time/random input. The scene-building code that consumes `exhaust_1` and `exhaust_2`, together with the particle and camera/uniform definitions, is missing.

# Executive summary
- No conforming code change can be determined from the supplied context.
- The renderer/scene-builder code and relevant WGSL structure and binding definitions are required.

# Updates
None.

# Status
MISSING CONTEXT