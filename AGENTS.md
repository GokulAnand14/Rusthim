# AGENTS.md — AI Coding Agent Guide for Rusthim

Read [docs/AI_AGENT_GUIDE.md](docs/AI_AGENT_GUIDE.md) for the full API reference and starter templates, and [.agents/skills/math-animation-craft/SKILL.md](.agents/skills/math-animation-craft/SKILL.md) before authoring new scenes.

## Repository Architecture

Rusthim is a Cargo workspace (`edition = "2024"`) organized into strict dependency layers:

```text
rusthim-core  (math, Beziers, VMobject/VGroup, shapes, Mesh3D, Camera, RateFunc, ValueTracker)
   ├── rusthim-anim   (Scene timeline, VHandle/MHandle, animations, updaters, always_redraw)
   ├── rusthim-text   (fontdb+ttf-parser Text, usvg SVGMobject, cached latex+dvisvgm MathTex/Tex)
   └── rusthim-plot   (NumberLine, Axes, NumberPlane, ThreeDAxes, DecimalNumber, TracedPath)
          └── rusthim-render (wgpu 30 4x MSAA renderer, lyon+rayon tessellator, egui player, FFmpeg exporter)
                 └── rusthim (facade + prelude) -> rusthim-cli (CLI + 7 built-in demos)
```

## Critical Invariants & Gotchas

1. **Random-access deterministic evaluation**: `Scene::evaluate_at(t)` clones initial scene state and replays segments up to `t` so the interactive player (`run_preview`) can scrub forward and backward freely. Never store hidden global mutable state outside `Scene` / `ValueTracker`.
2. **`geometry_version` vs `fill_version`**:
   - Rigid transforms (`shift`, `rotate`, `scale`) mutate `VMobject.transform: DMat4` only and reuse GPU vertex/index buffers with zero CPU re-tessellation.
   - Stroke-only progress (`Create`, `Write`) calls `mix_geometry(tag)` without invalidating `fill_version`, avoiding `FillTessellator` work.
   - Path-mutating animations (`Transform`, `always_redraw`) call `mix_full_geometry(tag)` using a deterministic tag (`alpha.to_bits()` / `t.to_bits()`) so consecutive morph frames invalidate cache while paused or completed frames stay cached.
3. **`Mesh3D` cheap cloning**: `Mesh3D` stores vertex/index slices inside `Arc<MeshGeometry>`. Keep large 3D meshes behind `Arc` and prefer `MeshTransform` (parallel `rayon` vertex lerp + `queue.write_buffer`) over spawning thousands of individual `VMobject`s.
4. **3D HUD overlays**: Call `.with_fixed_in_frame(true)` on 2D `Text` / `MathTex` overlays in 3D scenes so they pin to screen coordinates and bypass 3D depth testing.
5. **Layout inspection (`inspect`)**: Name axis/grid containers `.with_name("axes")` or `.with_name("grid")` so `inspect_scene` ignores expected curve-inside-axes overlap while catching real text/label collisions.
6. **Runtime tools**: Rendering MP4/GIF requires `ffmpeg` in `PATH`. `MathTex`/`Tex` requires `latex` + `dvisvgm` (cached in `.rusthim_cache/tex/`); `MathTex::new_or_fallback` falls back gracefully to `Text` if LaTeX is missing.

## Build, Test & Verification Commands

```powershell
# Unit tests across all workspace crates
cargo test --workspace

# Run built-in scene in interactive GPU preview (Space: play/pause, Drag: 3D orbit, Scroll: zoom)
cargo run --release -p rusthim-cli -- preview --scene showcase

# Storyboard & 2D layout audit (must report 0 unintended issues)
cargo run --release -p rusthim-cli -- inspect --scene showcase --out storyboard.png

# Export 1080p60 MP4 or GIF
cargo run --release -p rusthim-cli -- render --scene hairy_ball --quality high --out hairy_ball.mp4

# Headless 1080p GPU benchmark
cargo run --release -p rusthim-cli -- bench --scene showcase --frames 300
```
