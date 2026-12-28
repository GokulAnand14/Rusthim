# 3Blue1Brown Scene Patterns (Rusthim & Manim)

## 1. Context Dimming & Spotlight Hierarchy

Never erase context the viewer still needs. Dim prior steps to ~`0.25` opacity and emphasize the active piece with `Indicate` or `SurroundingRectangle`.

### Rusthim
```rust
// Dim previous formula while keeping it readable as context
scene.play(FadeIn::new(step2_h).with_shift(DOWN * 0.2));
scene.play(Indicate::new(focal_h).with_color(GOLD));
```

### Manim (CE / GX)
```python
self.play(prev_group.animate.set_opacity(0.25), FadeIn(next_step, shift=DOWN * 0.2))
self.play(Indicate(target_term, color=GOLD))
```

---

## 2. Live Mathematical Coupling (`ValueTracker` + `always_redraw`)

Instead of animating disconnected shapes, bind dependent visuals (tangent lines, dots, numeric readouts, epicycles) to a single `ValueTracker`.

### Rusthim
```rust
let x_t = scene.register_tracker(-2.0);
let ax_ref = axes.clone();
let _live = scene.always_redraw({
    let xt = x_t.clone();
    move |_| {
        let x = xt.get();
        let y = f(x);
        VGroup::group(vec![
            ax_ref.get_vertical_line(x, y, RED_B),
            ax_ref.get_tangent_line(f, x, 2.4, YELLOW),
            highlight_dot_on_curve(&ax_ref, x, y),
            DecimalNumber::new(x, 2, 24.0, GOLD_A).moved_to(dvec3(4.8, 2.2, 0.0)),
        ])
        .with_name("axes")
    }
});
scene.play(AnimateValue::new(x_t, 2.0).with_duration(2.5));
```

---

## 3. True Geometry Over Approximations

- **Spherical sampling**: Use the golden-angle Fibonacci lattice (`phi = pi * (sqrt(5) - 1)`) for uniform points on $S^2$, never naive `(u, v)` grids that bunch at the poles.
- **Smooth trajectories**: Use RK4 integration (`dt <= 0.012`) + Catmull-Rom cubic Bezier curves (`smooth_curve_subpath`) for ODEs like Lorenz attractors.
- **Conformal / nonlinear warps**: Subdivide grid lines (`NumberPlane::build_subdivided(28)`) before morphing so straight lines bend into smooth parabolas/circles.
- **Batched 3D fields**: When animating thousands of 3D arrows/hairs on a surface, pack them into a single `Mesh3D` and morph via `MeshTransform` (parallel vertex interpolation + single GPU `write_buffer`) rather than spawning 5,000 independent objects.

---

## 4. Intentional 3D Camera Choreography

1. Open at an understandable angle (`phi ~ 70 deg, theta ~ -45 deg`) so depth and axes read clearly right away.
2. Pair structural transitions (`MeshTransform` or `Create`) with a purposeful `CameraMove` toward the payoff angle (e.g., orbiting over the north pole to reveal the Hairy Ball cowlick).
3. Keep ambient rotation gentle (`0.20–0.35 rad/s`), never dizzying.
4. Pin equations and titles with `with_fixed_in_frame(true)` (`add_fixed_in_frame_mobjects`) in `UL` or `UR` with `buff >= 0.4`.

---

## 5. Audio-Driven Beat Sync (Kokoro TTS)

When narrating:
1. Never guess `run_time`; synthesize audio first to get `timings.json`.
2. For each beat `i` with `speech_duration_s` and `pause_after`:
   - Choose visual animation duration `anim_s = min(speech_duration_s * 0.85, 2.5)` so motion finishes *just before* the sentence ends, leaving `wait_s = total_beat_s - anim_s` for comprehension.
   - This guarantees the narration never drifts ahead of or behind the visuals.

---

## 6. Rusthim <-> Manim API Translation Quick Reference

| Concept | Rusthim (`rusthim::prelude::*`) | Manim CE / GX |
| :--- | :--- | :--- |
| Prepare hidden / visible | `scene.prepare(mob)` / `scene.add(mob)` | `self.play(Create(m))` / `self.add(m)` |
| Draw / write | `Create::new(h)`, `Write::new(h)` | `Create(m)`, `Write(m)` |
| Morph paths / 3D meshes | `Transform::new(h, target)`, `MeshTransform::new(mh, target)` | `Transform(a, b)` |
| Reactive redraw | `scene.register_tracker(v)` + `scene.always_redraw(...)` | `ValueTracker(v)` + `always_redraw(...)` |
| 3D camera & HUD | `scene.set_camera_orientation(phi, theta, gamma)`, `.with_fixed_in_frame(true)` | `self.set_camera_orientation(...)`, `self.add_fixed_in_frame_mobjects(...)` |
| Layout audit | `rusthim inspect --scene <name>` | `manimgx inspect scene.py` |
