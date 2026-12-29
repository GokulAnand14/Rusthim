<div align="center">

# RUSTHIM

**Real-Time GPU-Accelerated Mathematical & 3D Animation Engine in Rust**

Powered by `wgpu` (4× MSAA + Depth), `lyon` parallel Bezier tessellation, `rayon`, `ttf-parser`, `dvisvgm` LaTeX, and `egui` real-time scrubbing & 3D camera orbit.

<p>
  <a href="docs/AI_AGENT_GUIDE.md"><b>AI Agent Guide</b></a> ·
  <a href="llms.txt"><code>llms.txt</code></a> ·
  <a href="AGENTS.md"><code>AGENTS.md</code></a> ·
  <a href=".agents/skills/math-animation-craft/SKILL.md">3b1b Craft Skill</a>
</p>

</div>

---

## Featured: 3Blue1Brown Hairy Ball Theorem (`_2026/hairy_ball`)

Ported from 3Blue1Brown's [`_2026/hairy_ball`](https://github.com/3b1b/videos/tree/master/_2026/hairy_ball): **6,000 Fibonacci-lattice 3D tangent hairs** comb smoothly from a radial hedgehog into the stereographic dipole field, revealing the unavoidable north-pole singularity — rendered end-to-end at 1080p60 in **4.53 s** (**672.6 FPS** raw GPU).

<p align="center">
  <img src="docs/assets/hairy_ball.gif" alt="Hairy Ball Theorem Combing Animation" width="72%">
</p>

<p align="center">
  <img src="docs/assets/hairy_ball_spiky.png" alt="Radial Hedgehog State (6,000 hairs)" width="49%">
  <img src="docs/assets/hairy_ball_combed.png" alt="Combed Stereographic Dipole & Pole Singularity" width="49%">
</p>

<p align="center">
  <a href="docs/assets/hairy_ball.mp4">Watch / Download 1080p60 MP4 (<code>docs/assets/hairy_ball.mp4</code>)</a>
</p>

---

## Showcase Gallery

All animations and snapshots below were rendered directly by **Rusthim**:

<p align="center">
  <img src="docs/assets/showcase.gif" alt="Morph & MathTex Showcase" width="32%">
  <img src="docs/assets/calculus.gif" alt="Calculus, Riemann Rectangles & Live Tangent" width="32%">
  <img src="docs/assets/fourier.gif" alt="Fourier Series Epicycles" width="32%">
  <br>
  <img src="docs/assets/warp.gif" alt="Conformal Complex Plane Warp z^2 / 4" width="32%">
  <img src="docs/assets/surface3d.gif" alt="3D Parametric Surface & Orbiting Camera" width="32%">
  <img src="docs/assets/lorenz.gif" alt="Lorenz Strange Attractor in 3D" width="32%">
</p>

<p align="center">
  <img src="docs/assets/surface3d_hero.png" alt="1080p 3D Parametric Surface Render" width="49%">
  <img src="docs/assets/lorenz_hero.png" alt="1080p Lorenz Attractor Render" width="49%">
</p>

---

## Benchmarks vs ManimCE & ManimGX

Measured end-to-end (process launch → finished `1920×1080 @ 60fps` MP4) on an **NVIDIA GeForce RTX 2050 Laptop** (Windows 11), comparing **Rusthim** (`--encoder libx264 --preset fast`), **[ManimGX 0.1.1](https://github.com/academa-labs/manimgx)** (`--preset fast`), and **ManimCE 0.19.2** (`-qh --fps 60 --disable_caching`):

<p align="center">
  <img src="docs/assets/benchmark.svg" alt="Rusthim vs ManimGX vs ManimCE Benchmark Chart" width="100%">
</p>

| Scene | Resolution / Complexity | Rusthim (`libx264 fast`) | ManimGX `0.1.1` (`fast`) | ManimCE `0.19.2` (`-qh`) | Speedup vs ManimGX |
| :--- | :--- | :---: | :---: | :---: | :---: |
| **Morph & Math** | 1080p60 (`360–361` frames) | **3.70 s** (`2.64 s` internal) | `8.88 s` (`5.6 s` internal) | `12.04 s` *(Text fallback)* | **2.40× faster** |
| **Calculus & Live Tangent** | 1080p60 (`486`f Rusthim / `360`f GX,CE) | **4.76 s** (`102.1` wall fps) | `4.82 s` (`74.7` wall fps) | `12.84 s` *(Text fallback)* | **1.37× higher wall fps** |
| **3D Surface & Orbit** | 1080p60 (`56×56` Rusthim / `36×36` GX,CE) | **4.43 s** (`3.35 s` internal) | `14.03 s` (`12.1 s` internal) | `> 240 s` *(timed out)* | **3.17× faster** |
| **Hairy Ball (3b1b)** | 1080p60 (`6,000` 3D hairs Rusthim / `2,000` `Line` GX,CE) | **4.53 s** (`3.53 s` internal) | `10.28 s` *(`Line3D` >120 s)* | `> 60 s` *(timed out)* | **2.27× faster (3× hairs)** |
| **Lorenz Strange Attractor** | 1080p60 (`330` frames) | **4.90 s** (`2.48 s` internal) | — | — | — |

### Raw Headless GPU Frame Throughput (`rusthim bench --frames 300 --width 1920 --height 1080`)

- **3D Surface & Orbiting Camera**: **1,123.3 FPS** (`0.074 ms` CPU eval · `0.799 ms` GPU render+submit)
- **Fourier Epicycles** (`always_redraw` every frame): **1,087.4 FPS** (`0.050 ms` CPU eval · `0.854 ms` GPU render+submit)
- **Rusthim Showcase**: **1,003.7 FPS** (`0.128 ms` CPU eval · `0.848 ms` GPU render+submit)
- **Hairy Ball Theorem (`6,000` 3D hairs)**: **672.6 FPS** (`0.589 ms` CPU eval · `0.844 ms` GPU render+submit)

---

## Storyboard & Layout Inspector

`rusthim inspect` renders a multi-panel storyboard at every animation segment boundary and automatically flags out-of-frame bounds or unintended 2D overlaps:

```powershell
cargo run --release -p rusthim-cli -- inspect --scene showcase --out storyboard.png
```

<p align="center">
  <img src="docs/assets/storyboard_showcase.png" alt="Rusthim Inspect Storyboard Output" width="100%">
</p>

---

## Key Features

- **Real-Time Interactive Player (`winit` + `egui`)**: Scrub backward/forward at any timestamp, play/pause (`Space`), step frames (`Left`/`Right`), change speed (`0.5×–4×`), drag to orbit 3D camera, right-drag to pan, scroll to zoom, and reset (`R`) while watching live FPS/triangle telemetry.
- **Zero-Stall Triple-Buffered Exporter**: Overlaps CPU scene evaluation, parallel `rayon` Bezier tessellation, `wgpu` 4× MSAA rasterization, 3-slot async DMA readback, and a dedicated FFmpeg writer thread for MP4 (`libx264` / `h264_nvenc`) and two-pass palette GIF export.
- **2D & 3D Unified Pipeline**: Planar and 3D cubic Bezier `VMobject`s (`Circle`, `Square`, `Star`, `Polygon`, `Arrow`, `Brace`, `SurroundingRectangle`, `BackgroundRectangle`, `Underline`, `Cross`) render alongside depth-tested shaded `Mesh3D` surfaces (`Surface3D`, `Sphere`, `Torus`, `Cube`, `Prism`, `Cylinder`, `Cone`, `Arrow3D`), `MeshTransform`, and `fixed_in_frame` HUD overlays.
- **Typography, SVG, and Cached LaTeX**: Outlines system TrueType/OpenType fonts via `ttf-parser` + `fontdb`, parses arbitrary SVGs via `usvg`, and compiles `MathTex` / `Tex` through `latex` + `dvisvgm --no-fonts` with SHA-256 disk + memory caching.
- **Plotting & Dynamical Systems**: `NumberLine`, `Axes`, `NumberPlane` (nonlinear conformal warping), `ThreeDAxes`, smooth Catmull-Rom curve fitting, Riemann rectangles, areas, tangent lines, `DecimalNumber`, `TracedPath`, `ValueTracker`, updaters, and `always_redraw`.
- **AI Craft Skill + Kokoro-82M TTS** ([`.agents/skills/math-animation-craft`](.agents/skills/math-animation-craft/SKILL.md)): Teaches AI agents 3Blue1Brown visual pedagogy (intuition before symbols, continuity over slide-deck wipeouts, semantic color, intentional pacing) and includes [`kokoro_tts.py`](.agents/skills/math-animation-craft/scripts/kokoro_tts.py) for lightweight ONNX voiceover synthesis, beat-timing JSON, SRT subtitles, and FFmpeg audio muxing.

---

## Quick Start

### CLI Commands

```powershell
# Interactive real-time 2D/3D GPU preview window
cargo run --release -p rusthim-cli -- preview --scene hairy_ball
cargo run --release -p rusthim-cli -- preview --scene showcase

# List built-in scenes (showcase, calculus, fourier, warp, surface3d, lorenz, hairy_ball)
cargo run --release -p rusthim-cli -- list

# Render 1080p60 MP4 or 720p30 GIF
cargo run --release -p rusthim-cli -- render --scene hairy_ball --quality high --out hairy_ball.mp4
cargo run --release -p rusthim-cli -- render --scene fourier --quality medium --out fourier.gif

# Single-frame PNG snapshot & storyboard inspection
cargo run --release -p rusthim-cli -- snapshot --scene hairy_ball --time 4.6 --out hairy_ball.png
cargo run --release -p rusthim-cli -- inspect --scene showcase --out storyboard.png

# Headless 1080p GPU throughput benchmark
cargo run --release -p rusthim-cli -- bench --scene hairy_ball --frames 300
```

### Zero-Compile `.rhai` Scripting (Instant Iteration)

Install `rusthim` once (`cargo install --path crates/rusthim-cli --force`), then inspect, preview, or render `.rhai` scene scripts from any folder with zero Rust compilation (`<50 ms` startup):

```powershell
rusthim inspect examples/cramers_rule.rhai --out storyboard.png
rusthim render  examples/cramers_rule.rhai --quality high --out cramer.mp4
rusthim preview examples/cramers_rule.rhai
```

### Rust API Example

```rust
use rusthim::prelude::*;
use rusthim::render::{RenderQuality, export_mp4, run_preview};

fn main() {
    let mut scene = Scene::new("Euler Identity");
    let circle = scene.prepare(Circle::new(1.5).with_fill(BLUE, 0.35).with_stroke(BLUE_B, 4.0, 1.0));
    let eq = scene.prepare(MathTex::new_or_fallback(r"e^{i\pi} + 1 = 0").with_color(TEAL_A));

    scene.play(Create::new(circle).with_duration(1.0));
    scene.play(Transform::new(circle, Square::new(2.4).with_fill(TEAL, 0.45)));
    scene.play(Write::new(eq));

    run_preview(scene).unwrap();
    // or: export_mp4(&scene, "out.mp4", RenderQuality::High, true).unwrap();
}
```

---

## Workspace Architecture

| Crate | Responsibility |
| :--- | :--- |
| [`rusthim-core`](crates/rusthim-core) | 64-bit cubic Bezier paths, `VMobject`/`VGroup`, shapes, `Mesh3D` primitives, `Camera`, `RateFunc`, lock-free `ValueTracker` |
| [`rusthim-anim`](crates/rusthim-anim) | Random-access deterministic `Scene` evaluator, `Create`/`Write`/`Transform`/`MeshTransform`/`Indicate`/`CameraMove`, `always_redraw`, updaters |
| [`rusthim-text`](crates/rusthim-text) | `Text` (`fontdb` + `ttf-parser`), `SVGMobject` (`usvg`), SHA-256 cached `latex` + `dvisvgm` (`MathTex`, `Tex`) |
| [`rusthim-plot`](crates/rusthim-plot) | `NumberLine`, `Axes`, `NumberPlane`, `ThreeDAxes`, Catmull-Rom curves, Riemann rectangles, areas, `DecimalNumber`, `TracedPath` |
| [`rusthim-render`](crates/rusthim-render) | `wgpu` 4× MSAA 2D/3D GPU renderer, decoupled fill/stroke `lyon`+`rayon` cache, `winit`+`egui` player, triple-buffered FFmpeg exporter, `inspect` |
| [`rusthim-script`](crates/rusthim-script) | Zero-compile Rhai scripting engine (`eval_script_file` / `eval_script_str`) for instant `.rhai` scene iteration |
| [`rusthim`](crates/rusthim) | Ergonomic `rusthim::prelude::*` facade crate |
| [`rusthim-cli`](crates/rusthim-cli) | `rusthim` binary (`preview`, `render`, `snapshot`, `inspect`, `bench`, `list`) + 7 showcase scenes + `.rhai` runner |
