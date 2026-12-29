---
name: math-animation-craft
description: >-
  Guides creation of human-crafted, Grant Sanderson (3Blue1Brown)-caliber mathematical and
  scientific animations in Manim (CE/GL/GX) and Rusthim, with optional Kokoro-82M ONNX TTS
  narration and audio-visual beat syncing. Use whenever writing, designing, refactoring, or
  reviewing Manim or Rusthim scenes, educational math/CS/physics videos, or narrated explainers.
---

# Math Animation Craft (3Blue1Brown Principle Guide)

Write mathematical animations that feel **authored by a thoughtful teacher**, not auto-generated like a sterile slide deck. Every camera move, color choice, pause, and transformation must serve comprehension.

## The Five 3Blue1Brown Principles

1. **Intuition Before Symbolism**: Never open with a wall of equations or bulleted definitions. Start with a concrete geometric object, moving example, or visual puzzle. Let formulas arrive *after* the viewer already sees the pattern—equations compress an idea that was just earned visually.
2. **Continuous Visual Thread (No Slide-Deck Syndrome)**: Do not clear the screen (`FadeOut` everything -> `FadeIn` next topic) between ideas. Morph existing objects (`Transform`, `ReplacementTransform`, `TransformMatchingTex`, `MeshTransform`), slide them into a corner as context, or dim prior elements to `0.20–0.30` opacity while spotlighting the next step.
3. **Intentional Semantic Color**:
   - Background: deep ink/slate (`#0B0E14` or `#080B12`), never harsh pure white or noisy gradients.
   - Assign **1 color per mathematical role** and keep it consistent across geometry, curves, and equation terms (e.g., `BLUE_B` = domain/input/trajectory A, `TEAL` = output/area/flow, `GOLD`/`YELLOW` = active focal point, derivative, or singularity, `ORANGE`/`RED_B` = contrast/perturbed state).
   - Keep scaffolding (`Axes`, `NumberPlane`, reference `Sphere` wireframes) muted (`GRAY` / `BLUE_E` at `0.15–0.45` opacity) so the eye locks onto the mathematics immediately.
4. **Rhythm, Pacing & Breathing Room**:
   - Move smoothly (`smooth` / `there_and_back`), never abruptly. Typical timings: `Write`/`Create` `0.8–1.5 s`, `Transform` `1.2–2.2 s`, `CameraMove` `1.6–2.6 s`.
   - Always leave `wait(0.4–1.0)` after a reveal or transformation so the viewer registers what changed.
   - Direct attention sequentially: stagger groups with `LaggedStart` (`lag_ratio = 0.08–0.18`) instead of popping 20 items at once.
5. **Spatial & Mathematical Integrity**:
   - Compute real math—exact cubic Beziers, Jacobians, RK4 ODE integration, Fibonacci sphere lattices, `ValueTracker` + `always_redraw`—never fake shapes or eyeballed tangents.
   - Maintain generous margins (`buff >= 0.4` from edges, `buff >= 0.25` between labels). In 3D scenes, pin HUD formulas with `fixed_in_frame` (`UL`/`UR`), never floating behind rotating meshes.

## Anti-Slop Checklist (Reject These Patterns)

- **Slide-deck wipeouts**: Calling `FadeOut` on every object every 2 seconds instead of transforming or contextualizing.
- **Rainbow soup**: Assigning random bright colors with no semantic link between diagram and equation.
- **HUD collisions**: Placing `MathTex` near top-center where Y-axis arrows or titles collide.
- **Dead-fish or chaotic motion**: Zero `wait()` pauses, or spinning 4 unrelated elements simultaneously.
- **Unverified renders**: Delivering scene code without inspecting rendered frames for overlap/clipping.

## Standard Workflow

1. **Plan a Beat Sheet (4–8 Beats)** before coding:
   For each beat write: `Beat | Narration | Visual State & Continuity | Camera | Duration`.
2. **Optional Narration via Kokoro TTS** (when voiceover is requested):
   - Write beat narration JSON and synthesize audio + exact durations with [kokoro_tts.py](./scripts/kokoro_tts.py).
   - Use the generated `timings.json` so each `play` + `wait` sequence matches `total_beat_s` cleanly.
3. **Author the Scene**:
   - **In Rusthim, default to a zero-compile `.rhai` script** (`rusthim inspect my_scene.rhai`, `rusthim render my_scene.rhai`) instead of spawning a new Cargo crate with `--release`. Only author Rust code directly inside the workspace when you need custom `rayon` physics/3D loops.
   - Read [3b1b_patterns.md](./references/3b1b_patterns.md) for concrete Rusthim and Manim idioms (context dimming, `ValueTracker` coupling, conformal warps, 3D choreography).
4. **Inspect & Audit Pixels**:
   - Run `rusthim inspect my_scene.rhai --out storyboard.png` (or `rusthim inspect --scene <name> --out storyboard.png` / `manimgx inspect`).
   - Open the storyboard/PNG frames visually and fix any overlap, clipping, or unreadable text before finishing.
5. **Render & Mux Audio (if narrated)**:
   - Export 1080p60 MP4 (`rusthim render my_scene.rhai --quality high --out out.mp4` or `--scene <name>`).
   - Mux TTS track: `python scripts/kokoro_tts.py mux --video out.mp4 --audio narration_full.wav --out out_narrated.mp4`.
