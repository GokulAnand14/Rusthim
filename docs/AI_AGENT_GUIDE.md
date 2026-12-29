# Rusthim AI Agent Developer Guide

This document gives AI coding agents everything needed to write, preview, inspect, and render **Rusthim** mathematical animations without guessing APIs or reading every crate source file.

For visual craft, 3Blue1Brown pedagogy, and optional **Kokoro-82M ONNX TTS** voiceover syncing, also read [`.agents/skills/math-animation-craft/SKILL.md`](../.agents/skills/math-animation-craft/SKILL.md).

---

## 1. Prerequisites & Zero-Compile Setup (Read First!)

> **IMPORTANT FOR AI AGENTS**: Never spin up a brand-new standalone `Cargo.toml` crate with `--release` just to render one scene—that recompiles ~400 dependencies (`wgpu`, `usvg`, `egui`, `naga`).
> Instead, write a **zero-compile `.rhai` script** and execute it directly with the `rusthim` CLI (`<50 ms` startup, zero Rust compilation!).

- **Zero-compile CLI (Recommended)**: Install `rusthim` once (`cargo install --git https://github.com/GokulAnand14/Rusthim rusthim-cli` or `cargo install --path crates/rusthim-cli --force`), then write any `scene.rhai` and run:
  ```powershell
  rusthim inspect scene.rhai --out storyboard.png
  rusthim render  scene.rhai --quality high --out scene.mp4
  rusthim preview scene.rhai
  ```
- **Rust scene development (heavy custom `rayon` sims)**: Author inside the workspace (`crates/rusthim-cli/src/demos.rs` or an example) and run `cargo run -p rusthim-cli -- ...` (`[profile.dev.package."*"] opt-level = 3` keeps runtime GPU/CPU fast while skipping per-edit LTO).
- **FFmpeg** (`ffmpeg` in `PATH`): required for `render` / `export_mp4` (`.mp4`, `.gif`).
- **LaTeX + dvisvgm** (`latex`, `dvisvgm` in `PATH`): optional; required for `MathTex` / `Tex` vector typesetting (cached under `.rusthim_cache/tex/`). Use `MathTex::new_or_fallback(...)` (`MathTex(...)` in Rhai) for safe fallback to system `Text`.

Always start a compiled Rust file with:

```rust
use rusthim::prelude::*;
use rusthim::render::{RenderQuality, export_mp4, inspect_scene, render_png, run_preview};
```

---

## 2. Core Mental Model

1. **Frame coordinates**: Default 2D camera has `frame_height = 8.0` (`y in [-4.0, 4.0]`; at 16:9 `x in [-7.11, 7.11]`). Constants: `ORIGIN`, `UP`, `DOWN`, `LEFT`, `RIGHT`, `OUT`, `IN`, `UL`, `UR`, `DL`, `DR`.
2. **Handles (`VHandle`, `MHandle`)**:
   - `scene.prepare(mob)` -> registers a `VMobject` **initially hidden** (`visible = false`), returning `VHandle`. Use before `Create`, `Write`, `FadeIn`, `GrowFromCenter`.
   - `scene.add(mob)` -> registers a `VMobject` **visible from `t = 0`**, returning `VHandle`.
   - `scene.prepare_mesh(mesh)` / `scene.add_mesh(mesh)` -> same for 3D `Mesh3D`, returning `MHandle`.
3. **Playing animations**:
   - Single animation: `scene.play(Create::new(h).with_duration(1.0));`
   - Parallel animations: `scene.play_all(vec![Box::new(Create::new(a)), Box::new(Write::new(b))]);`
   - Pause: `scene.wait(0.6);`
4. **Live reactivity**:
   - Trackers: `let x = scene.register_tracker(0.0);`
   - Frame-rebuilt geometry: `scene.always_redraw(move |t| { ... })`
   - Mutating updater: `scene.add_updater(handle, move |mob, t| { ... })`
   - Animate tracker: `scene.play(AnimateValue::new(x, 3.0).with_duration(2.0));`

---

## 3. Exact `rusthim::prelude::*` API Reference

### 2D Vector Shapes (`VMobject` constructors)
- `Circle::new(radius)`
- `Dot::new(point, radius)`, `Dot::default_dot(point)`, `Dot::small(point)`
- `Arc::new(radius, start_angle, angle)`
- `Sector::new(inner_radius, outer_radius, start_angle, angle)`
- `Annulus::new(inner_radius, outer_radius)`
- `Rectangle::new(width, height)`, `Square::new(side_length)`
- `RoundedRectangle::new(width, height, corner_radius)`
- `Polygon::new(&[DVec3])`, `RegularPolygon::new(n, radius)`, `Triangle::new(radius)`
- `Star::new(n, outer_radius, inner_radius)`
- `Line::new(start, end)`, `DashedLine::new(start, end, dash_length, gap_ratio)`
- `Arrow::new(start, end)`, `Arrow::with_options(start, end, tip_length, buff)`
- `DoubleArrow::new(start, end, tip_length)`, `Vector::new(dir)`, `Vector::colored(dir, color)`
- `Brace::new(&target_mob, direction, buff)`
- `SurroundingRectangle::new(&target, buff, color)`, `SurroundingRectangle::rounded(&target, buff, corner_radius, color)`
- `BackgroundRectangle::new(&target, buff, color, opacity)`
- `Underline::new(&target, buff, color)`, `Cross::new(&target, color)`
- `VGroup::group(vec![...])` (alias for `VMobject`)

### `VMobject` Styling & Layout Methods
- **Style** (both `.with_*` builder and `.set_*` mutator forms exist):
  - `with_color(color)` / `with_fill(color, opacity)` / `with_fill_opacity(opacity)`
  - `with_stroke(color, width, opacity)` / `with_stroke_width(width)` / `with_opacity(opacity)`
  - `with_z_index(z)` / `with_fixed_in_frame(true)` / `with_name("axes")`
- **Transforms** (mutators and fluent `shifted`/`scaled`/`rotated`/`moved_to`):
  - `shift(delta)` / `shifted(delta)`
  - `scale(factor)` / `scaled(factor)` / `scale_about(factor, point)`
  - `rotate(angle_rad)` / `rotated(angle_rad)` / `rotate_axis(angle_rad, axis)` / `rotate_about(angle_rad, axis, point)`
  - `flip(axis)` / `move_to(target)` / `moved_to(target)` / `center()`
  - `set_width(w)` / `set_height(h)`
- **Relative positioning**:
  - `next_to(&target, direction, buff)` / `with_next_to(&target, direction, buff)`
  - `align_to(&target, direction)`
  - `to_edge(edge, buff)` / `with_to_edge(edge, buff)` / `to_corner(corner, buff)`
  - `arrange(direction, buff)` / `with_arranged(direction, buff)` / `arrange_in_grid(cols, buff_x, buff_y)`

### Text, SVG & LaTeX
- `Text::new("Hello")`, `Text::with_size("Hello", 48.0)`, `Text::styled("Hello", TextStyle { ... })`
- `MathTex::new(r"e^{i\pi}+1=0") -> Result<VMobject, TextError>`
- `MathTex::new_or_fallback(r"e^{i\pi}+1=0") -> VMobject`
- `Tex::new(r"\LaTeX")`
- `SVGMobject::from_file(path)` / `SVGMobject::from_str(svg)`

### Plotting (`rusthim-plot`)
- `NumberLine::new(min, max, step).with_length(10.0).with_numbers(true).with_tip(true).into_vmobject()`
- `Axes::new(x_range, y_range).with_lengths(x_len, y_len).with_center(c).with_numbers(true)`:
  - `axes.into_vmobject()`, `axes.c2p(x, y)`, `axes.get_axis_labels("x", "y")`
  - `axes.plot(|x| ..., Some((x0, x1)), samples, color)`
  - `axes.plot_parametric(|t| (x, y), (t0, t1), samples, color)`
  - `axes.get_area(|x| ..., (x0, x1), samples, color, opacity)`
  - `axes.get_riemann_rectangles(|x| ..., (x0, x1), dx, start_color, end_color, opacity)`
  - `axes.get_tangent_line(|x| ..., x, length, color)`
  - `axes.get_vertical_line(x, y, color)`
  - `highlight_dot_on_curve(&axes, x, y)`
- `NumberPlane { ... }.build_subdivided(28)` / `.warped(|p| ...)`
- `DecimalNumber::new(value, decimals, font_size, color)`
- `TracedPath::sample(t_start, t_end, samples, color, stroke_width, |t| dvec3(...))`

### 3D Primitives & Surfaces (`Mesh3D`)
- `Surface3D::build(u_range, v_range, u_res, v_res, |u, v| dvec3(...))`
- `Surface3D::build_colored(u_range, v_range, u_res, v_res, pos_fn, color_fn)`
- `Sphere::new(radius, u_res, v_res)`
- `Torus::new(major_radius, minor_radius, u_res, v_res)`
- `Cube::new(side_length)`, `Prism::new(dvec3(w, h, d))`
- `Cylinder::new(radius, height, radial_res)`, `Cone::new(base_radius, height, radial_res)`
- `Line3D::new(start, end, thickness, color)`, `Arrow3D::new(start, end, thickness, color)`
- `ThreeDAxes { ... }`: `.axis_meshes()`, `.xy_grid_mesh()`, `.plot_surface(...)`, `.plot_parametric_curve_3d(...)`, `.c2p(x, y, z)`
- `Mesh3D` modifiers: `.with_color(c)`, `.with_opacity(a)`, `.with_wireframe(Option<Color>)`, `.with_shaded(bool)`, `.shifted(v)`, `.scaled(s)`, `.rotate(angle, axis)`

### Animations & Camera
- Vector lifecycle: `Create::new(h)`, `Uncreate::new(h)`, `Write::new(h)`, `FadeIn::new(h).with_shift(v).with_scale(s)`, `FadeOut::new(h)`, `GrowFromCenter::new(h)`, `GrowFromCenter::spin_in(h)`
- Motion & emphasis: `Shift::new(h, delta)`, `MoveTo::new(h, pos)`, `Rotate::new(h, angle).with_axis(ax).about(pt)`, `Scale::new(h, factor).about(pt)`, `Indicate::new(h).with_color(c).with_scale(s)`, `Circumscribe::new(h)`, `Flash::on(h)` / `Flash::at(pt)`
- Morphing: `Transform::new(h, target_vmobject)`, `Transform::replacement(src_h, dst_h)`
- Trackers & combinators: `AnimateValue::new(tracker, target)`, `AnimationGroup::new(vec)`, `AnimationGroup::lagged(vec, lag_ratio)`, `AnimationGroup::succession(vec)`
- 3D & camera: `MeshFadeIn::new(mh)`, `MeshTransform::new(mh, target_mesh)`, `MeshRotate::new(mh, angle, axis)`, `CameraMove::new().phi(rad).theta(rad).gamma(rad).center(pt).frame_height(h)`
- All animations support `.with_duration(secs)` and `.with_rate_func(RateFunc::...)` (`Smooth`, `Linear`, `DoubleSmooth`, `RushInto`, `RushFrom`, `ThereAndBack`, `EaseOutBack`, etc.).
- Scene camera helpers: `scene.set_camera_orientation(phi, theta, gamma)`, `scene.begin_ambient_camera_rotation(theta_rate, phi_rate)`, `scene.stop_ambient_camera_rotation()`.

### Colors
`BLUE`, `BLUE_A`..`BLUE_E`, `TEAL`, `TEAL_A`..`TEAL_E`, `GREEN`, `GREEN_A`..`GREEN_E`, `YELLOW`, `YELLOW_A`..`YELLOW_E`, `GOLD`, `GOLD_A`..`GOLD_E`, `RED`, `RED_A`..`RED_E`, `GRAY`, `GRAY_A`..`GRAY_E`, `MAROON`, `PURPLE`, `PINK`, `ORANGE`, `WHITE`, `BLACK`, `BG_DARK`, `TRANSPARENT`, `Color::from_hex("#58C4DD")` (`hex("#58C4DD")` in Rhai), `color.with_alpha(0.5)`, `color.lerp(other, t)`.

---

## 4. Zero-Compile Rhai Scripting (`*.rhai`)

See [`examples/cramers_rule.rhai`](../examples/cramers_rule.rhai) for a full 3b1b worked example. Scripts automatically receive a pre-bound `scene` plus `ORIGIN`, `UP`, `DOWN`, `LEFT`, `RIGHT`, `UL`, `UR`, `DL`, `DR`, `PI`, `TAU`, `DEGREES`, and all color constants above.

- **Vectors & Math**: `vec2(x, y)`, `dvec3(x, y, z)`, `+`, `-`, `*`, `/`, `.x/.y/.z`, `sin`, `cos`, `tan`, `sqrt`, `exp`, `abs`, `pow`, `clamp`, `to_radians`, `to_degrees`.
- **Shapes & Text**: `Circle(r)`, `Dot(p)`, `Dot(p, r)`, `Square(s)`, `Rectangle(w, h)`, `RoundedRectangle(w, h, r)`, `Triangle(r)`, `RegularPolygon(n, r)`, `Polygon([p0, ...])`, `Star(n, ro, ri)`, `Arc(r, a0, da)`, `Sector(ri, ro, a0, da)`, `Annulus(ri, ro)`, `Line(a, b)`, `DashedLine(a, b, dash, gap)`, `Arrow(a, b)`, `DoubleArrow(a, b, tip)`, `Vector(d)`, `Brace(target, dir, buff)`, `SurroundingRectangle(target, buff, color)`, `BackgroundRectangle(target, buff, color, op)`, `Underline(target, buff, color)`, `Cross(target, color)`, `VGroup([...])`, `Text(s)`, `Text(s, size)`, `MathTex(tex)`, `Tex(tex)`, `SVG(path_or_xml)`, `DecimalNumber(val, prec, size, color)`.
- **Styling & Layout**: `.with_color(c)`, `.with_fill(c, op)`, `.with_stroke(c, w, op)`, `.with_opacity(op)`, `.with_z_index(z)`, `.with_fixed_in_frame(true)`, `.with_name("axes")`, `.shifted(d)`, `.scaled(s)`, `.rotated(a)`, `.moved_to(p)`, `.with_to_edge(edge, buff)`, `.with_next_to(target, dir, buff)`, `.with_arranged(dir, buff)`, plus mutators `.shift/.scale/.rotate/.move_to/.next_to/.align_to/.to_edge/.to_corner/.arrange/.arrange_in_grid`.
- **Plots & 3D**: `Axes(x0, x1, xs, y0, y1, ys).with_lengths(xl, yl).with_center(p).with_numbers(true)` -> `.vmobject()`, `.c2p(x, y)`, `.plot(fn, x0, x1, n, c)`, `.get_area(...)`, `.get_riemann(...)`, `.get_tangent(...)`, `.highlight_dot(x, y)`; `NumberPlane(...)` -> `.build_subdivided(n)`, `.warped(fn)`; `ThreeDAxes(...)`, `Sphere`, `Torus`, `Cube`, `Cylinder`, `Cone`, `Line3D`, `Arrow3D`, `Surface3D`.
- **Animations & Scene**: `scene.prepare(m)`, `scene.add(m)`, `scene.prepare_mesh(m)`, `scene.add_mesh(m)`, `scene.play(anim)` or `scene.play([a1, a2])`, `scene.wait(s)`, `scene.register_tracker(v)`, `scene.always_redraw(|t| ...)`. Animations: `Create(h)`, `Write(h)`, `FadeIn(h)`, `FadeOut(h)`, `GrowFromCenter(h)`, `SpinIn(h)`, `Shift(h, d)`, `MoveTo(h, p)`, `Rotate(h, a)`, `Scale(h, s)`, `Indicate(h)` / `Indicate(h, c)`, `Circumscribe(h)`, `Flash(h)`, `Transform(h, target)`, `ReplacementTransform(a, b)`, `AnimateValue(vt, target)`, `MeshFadeIn(mh)`, `MeshTransform(mh, target)`, `MeshRotate(mh, a, axis)`, `CameraMove().phi(p).theta(t)` — all support `.duration(secs)` and `.rate("smooth"|"linear"|"there_and_back"|...)`.

```rhai
scene.set_background(hex("#0B0E14"));
let c = scene.prepare(Circle(1.4).with_fill(BLUE, 0.35).with_stroke(BLUE_B, 4.0, 1.0));
let eq = scene.prepare(MathTex("e^{i\\pi} + 1 = 0").with_color(TEAL_A).with_to_edge(UP, 0.5));
scene.play([Create(c).duration(1.0), Write(eq).duration(1.0)]);
scene.wait(0.4);
scene.play(Transform(c, Square(2.3).with_fill(TEAL, 0.4)).duration(1.2));
scene.play(Indicate(eq, GOLD).duration(0.8));
```

---

## 5. Verified Rust Starter Templates

### Template A: 2D Geometry + LaTeX Morph
```rust
use rusthim::prelude::*;
use rusthim::render::{RenderQuality, export_mp4};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut scene = Scene::new("Euler Intro");
    scene.set_background(Color::from_hex("#0B0E14")?);

    let circle = scene.prepare(
        Circle::new(1.4).with_fill(BLUE, 0.35).with_stroke(BLUE_B, 4.5, 1.0),
    );
    let mut eq = MathTex::new_or_fallback(r"e^{i\pi} + 1 = 0").with_color(TEAL_A);
    eq.to_edge(UP, 0.55);
    let eq_h = scene.prepare(eq);

    scene.play_all(vec![
        Box::new(Create::new(circle).with_duration(1.0)),
        Box::new(Write::new(eq_h).with_duration(1.1)),
    ]);
    scene.wait(0.4);
    scene.play(Transform::new(circle, Square::new(2.3).with_fill(TEAL, 0.4)).with_duration(1.2));
    scene.play(Indicate::new(eq_h).with_color(GOLD));
    scene.wait(0.5);

    export_mp4(&scene, "euler.mp4", RenderQuality::High, true)?;
    Ok(())
}
```

### Template B: Reactive Graph (`Axes` + `ValueTracker` + `always_redraw`)
```rust
use rusthim::prelude::*;

pub fn build_plot_scene() -> Scene {
    let mut scene = Scene::new("Reactive Derivative");
    let axes = Axes::new((-3.0, 3.0, 1.0), (-1.0, 4.0, 1.0))
        .with_lengths(9.0, 5.0)
        .with_center(DOWN * 0.3);
    let f = |x: f64| 0.25 * x * x + 0.5;

    let ax_h = scene.prepare(axes.into_vmobject().with_name("axes"));
    let curve_h = scene.prepare(axes.plot(f, Some((-2.8, 2.8)), 120, BLUE_B).with_name("axes"));

    scene.play(Create::new(ax_h).with_duration(0.9));
    scene.play(Create::new(curve_h).with_duration(1.0));

    let xt = scene.register_tracker(-2.0);
    let ax_ref = axes.clone();
    let _live = scene.always_redraw({
        let xt = xt.clone();
        move |_| {
            let x = xt.get();
            let y = f(x);
            VGroup::group(vec![
                ax_ref.get_tangent_line(f, x, 2.2, YELLOW),
                highlight_dot_on_curve(&ax_ref, x, y),
            ])
            .with_name("axes")
        }
    });

    scene.play(AnimateValue::new(xt, 2.0).with_duration(2.5));
    scene.wait(0.4);
    scene
}
```

### Template C: 3D Surface + Camera Orbit + Pinned HUD
```rust
use rusthim::prelude::*;

pub fn build_3d_scene() -> Scene {
    let mut scene = Scene::new("Wave Surface");
    scene.set_camera_orientation(68.0_f64.to_radians(), -50.0_f64.to_radians(), 0.0);

    let axes3d = ThreeDAxes::default();
    for m in axes3d.axis_meshes() {
        scene.add_mesh(m);
    }
    let surf = axes3d
        .plot_surface(|x, y| (x * x + y * y).sqrt().cos(), 48, 48, BLUE_E, ORANGE)
        .with_opacity(1.0);
    let surf_h = scene.prepare_mesh(surf);

    let mut hud = MathTex::new_or_fallback(r"z = \cos\sqrt{x^2+y^2}")
        .with_color(WHITE)
        .scaled(0.8)
        .with_fixed_in_frame(true);
    hud.to_corner(UL, 0.45);
    let hud_h = scene.prepare(hud);

    scene.begin_ambient_camera_rotation(0.3, 0.0);
    scene.play_all(vec![
        Box::new(MeshFadeIn::new(surf_h).with_duration(1.2)),
        Box::new(Write::new(hud_h).with_duration(1.0)),
    ]);
    scene.play(CameraMove::new().phi(45.0_f64.to_radians()).with_duration(2.0));
    scene.stop_ambient_camera_rotation();
    scene
}
```

---

## 6. CLI Reference (`rusthim-cli`)

- `rusthim list` — list built-in scenes (`showcase`, `calculus`, `fourier`, `warp`, `surface3d`, `lorenz`, `hairy_ball`).
- `rusthim preview [file.rhai] [--scene <name>]` — open interactive `winit` + `egui` window (scrub, step, speed, 3D orbit/pan/zoom).
- `rusthim render [file.rhai] [--scene <name>] --quality <low|medium|high|ultra> --preset <ultrafast|superfast|veryfast|fast|medium> --encoder <auto|libx264|nvenc> --out <file.mp4|file.gif>` — headless GPU render.
- `rusthim inspect [file.rhai] [--scene <name>] --out storyboard.png` — render segment-end storyboard + 2D overlap/bounds diagnostics.
- `rusthim snapshot [file.rhai] [--scene <name>] --time <secs> --out frame.png` — render single 1080p PNG frame.
- `rusthim bench [file.rhai] [--scene <name>] --frames 300 --width 1920 --height 1080` — measure raw eval + GPU throughput.
