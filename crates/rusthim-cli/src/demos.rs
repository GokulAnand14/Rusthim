use std::f64::consts::{FRAC_PI_2, PI, TAU};

use rusthim::prelude::*;

pub fn scene_names() -> &'static [&'static str] {
    &["showcase", "calculus", "fourier", "warp", "surface3d", "lorenz"]
}

pub fn build_scene(name: &str) -> Option<Scene> {
    match name {
        "showcase" => Some(showcase_scene()),
        "calculus" => Some(calculus_scene()),
        "fourier" => Some(fourier_scene()),
        "warp" => Some(complex_warp_scene()),
        "surface3d" => Some(surface_3d_scene()),
        "lorenz" => Some(lorenz_scene()),
        _ => None,
    }
}

pub fn showcase_scene() -> Scene {
    let mut scene = Scene::new("Rusthim Showcase");
    scene.set_background(Color::from_hex("#0E1118").unwrap());

    let mut title = Text::with_size("RUSTHIM", 64.0).with_color(BLUE);
    title.to_edge(UP, 0.55);
    let title_h = scene.prepare(title);

    let mut subtitle =
        Text::with_size("Real-Time GPU Mathematical Animation Engine", 28.0).with_color(GRAY_A);
    subtitle.next_to_raw(&scene, title_h, DOWN, 0.25);
    let subtitle_h = scene.prepare(subtitle);

    let mut circle = Circle::new(1.35)
        .with_fill(BLUE, 0.35)
        .with_stroke(BLUE_B, 5.0, 1.0);
    circle.shift(LEFT * 4.1 + DOWN * 0.45);
    let c_h = scene.prepare(circle);

    let mut star = Star::new(5, 1.45, 0.65)
        .with_fill(GOLD, 0.45)
        .with_stroke(GOLD_A, 5.0, 1.0);
    star.shift(RIGHT * 4.1 + DOWN * 0.45);
    let s_h = scene.prepare(star);

    let eq = MathTex::new_or_fallback(r"e^{i\pi} + 1 = 0")
        .with_color(TEAL_A)
        .scaled(1.2)
        .shifted(DOWN * 0.45);
    let eq_h = scene.prepare(eq);

    scene.play_all(vec![
        Box::new(Write::new(title_h).with_duration(0.9)),
        Box::new(FadeIn::new(subtitle_h).with_shift(UP * 0.2).with_duration(0.9)),
    ]);
    scene.play_all(vec![
        Box::new(Create::new(c_h).with_duration(1.0)),
        Box::new(Create::new(s_h).with_duration(1.0)),
        Box::new(Write::new(eq_h).with_duration(1.1)),
    ]);

    scene.play_all(vec![
        Box::new(Indicate::new(eq_h).with_color(YELLOW).with_duration(0.8)),
        Box::new(Rotate::new(s_h, TAU / 5.0).with_duration(0.8)),
    ]);

    let square = Square::new(2.2)
        .with_fill(TEAL, 0.45)
        .with_stroke(TEAL_A, 5.0, 1.0)
        .shifted(LEFT * 4.1 + DOWN * 0.45);
    let hex = RegularPolygon::new(6, 1.4)
        .with_fill(PURPLE, 0.45)
        .with_stroke(PURPLE_A, 5.0, 1.0)
        .shifted(RIGHT * 4.1 + DOWN * 0.45);

    scene.play_all(vec![
        Box::new(Transform::new(c_h, square).with_duration(1.1)),
        Box::new(Transform::new(s_h, hex).with_duration(1.1)),
    ]);

    scene.play_all(vec![
        Box::new(Circumscribe::new(eq_h).with_color(GOLD).with_duration(1.0)),
        Box::new(Flash::on(c_h).with_color(TEAL_A).with_duration(0.8)),
        Box::new(Flash::on(s_h).with_color(PURPLE_A).with_duration(0.8)),
    ]);

    scene.wait(0.4);
    scene.play_all(vec![
        Box::new(FadeOut::new(c_h).with_shift(LEFT * 0.6).with_duration(0.7)),
        Box::new(FadeOut::new(s_h).with_shift(RIGHT * 0.6).with_duration(0.7)),
        Box::new(FadeOut::new(eq_h).with_scale(0.85).with_duration(0.7)),
        Box::new(FadeOut::new(title_h).with_shift(UP * 0.3).with_duration(0.7)),
        Box::new(FadeOut::new(subtitle_h).with_shift(UP * 0.3).with_duration(0.7)),
    ]);

    scene
}

/// Extension trait for positioning against an already-registered scene object cleanly.
trait NextToSceneExt {
    fn next_to_raw(&mut self, scene: &Scene, handle: VHandle, dir: DVec3, buff: f64);
}
impl NextToSceneExt for VMobject {
    fn next_to_raw(&mut self, scene: &Scene, handle: VHandle, dir: DVec3, buff: f64) {
        let state = scene.evaluate_at(0.0);
        if let Some(target) = state.get_v(handle.0) {
            self.next_to(target, dir, buff);
        }
    }
}

pub fn calculus_scene() -> Scene {
    let mut scene = Scene::new("Calculus & Live Tangents");
    scene.set_background(Color::from_hex("#0D1017").unwrap());

    let mut header = Text::with_size("Fundamental Theorem & Live Tangent", 32.0).with_color(WHITE);
    header.to_corner(UL, 0.4);
    let header_h = scene.prepare(header);

    let mut formula = MathTex::new_or_fallback(r"\int_a^b f(x)\,dx = F(b) - F(a)")
        .with_color(GOLD_A)
        .scaled(0.75);
    formula.to_corner(UR, 0.4);
    let formula_h = scene.prepare(formula);

    let axes = Axes::new((-3.0, 3.0, 1.0), (-1.0, 4.0, 1.0))
        .with_lengths(9.6, 5.0)
        .with_center(DOWN * 0.55);
    let f = |x: f64| 0.16 * x * x * x - 0.65 * x + 1.5;

    let axes_mob = axes.into_vmobject().with_name("axes");
    let curve_mob = axes.plot(f, Some((-2.8, 2.8)), 140, BLUE_B).with_name("axes");
    let riemann = axes
        .get_riemann_rectangles(f, (-2.2, 2.2), 0.32, BLUE_D, TEAL, 0.42)
        .with_name("axes");
    let smooth_area = axes
        .get_area(f, (-2.2, 2.2), 90, TEAL_C, 0.38)
        .with_name("axes");

    let axes_h = scene.prepare(axes_mob);
    let curve_h = scene.prepare(curve_mob);
    let riemann_h = scene.prepare(riemann);

    scene.play_all(vec![
        Box::new(Write::new(header_h).with_duration(0.8)),
        Box::new(Create::new(axes_h).with_duration(1.0)),
    ]);
    scene.play_all(vec![
        Box::new(Create::new(curve_h).with_duration(1.1)),
        Box::new(Write::new(formula_h).with_duration(1.0)),
    ]);
    scene.play(FadeIn::new(riemann_h).with_duration(0.9));
    scene.play(Transform::new(riemann_h, smooth_area).with_duration(1.0));

    let x_tracker = scene.register_tracker(-2.2);
    let ax_clone = axes.clone();
    let _tracker_vis = scene.always_redraw({
        let xt = x_tracker.clone();
        move |_| {
            let x = xt.get();
            let y = f(x);
            let dot = highlight_dot_on_curve(&ax_clone, x, y);
            let tan = ax_clone.get_tangent_line(f, x, 2.4, YELLOW);
            let vline = ax_clone.get_vertical_line(x, y, RED_B);
            VGroup::group(vec![vline, tan, dot]).with_name("axes")
        }
    });

    scene.play(
        AnimateValue::new(x_tracker.clone(), 2.2)
            .with_duration(2.5)
            .with_rate_func(RateFunc::Smooth),
    );
    scene.play(
        AnimateValue::new(x_tracker, 0.3)
            .with_duration(1.2)
            .with_rate_func(RateFunc::Smooth),
    );
    scene.wait(0.4);
    scene
}

pub fn fourier_scene() -> Scene {
    let mut scene = Scene::new("Fourier Epicycles");
    scene.set_background(Color::from_hex("#0A0D14").unwrap());

    let mut title = Text::with_size("Fourier Series Square Wave", 34.0).with_color(TEAL_A);
    title.to_edge(UP, 0.4);
    scene.add(title);

    let mut eq = MathTex::new_or_fallback(
        r"f(t) = \frac{4}{\pi}\sum_{k=0}^{N} \frac{\sin((2k+1)t)}{2k+1}",
    )
    .with_color(GRAY_A)
    .scaled(0.8);
    eq.to_edge(DOWN, 0.35);
    scene.add(eq);

    let phase = scene.register_tracker(0.0);
    let _epicycles = scene.always_redraw({
        let phase = phase.clone();
        move |_| {
            let t = phase.get();
            let origin = dvec3(-3.0, 0.0, 0.0);
            let mut center = origin;
            let mut parts = Vec::new();
            let terms = 6usize;

            for k in 0..terms {
                let n = (2 * k + 1) as f64;
                let radius = 1.45 * (4.0 / (PI * n));
                let angle = n * t;
                let next = center + dvec3(radius * angle.cos(), radius * angle.sin(), 0.0);

                let c = Circle::new(radius)
                    .with_stroke(BLUE_D.with_alpha(0.55), 1.8, 0.7)
                    .shifted(center);
                let arm = Line::new(center, next).with_stroke(WHITE, 2.2, 0.9);
                parts.push(c);
                parts.push(arm);
                center = next;
            }

            let tip_dot = Dot::new(center, 0.07).with_fill(YELLOW, 1.0);
            let wave_start_x = 0.2;
            let connector = DashedLine::new(
                center,
                dvec3(wave_start_x, center.y, 0.0),
                0.12,
                0.45,
            )
            .with_stroke(YELLOW.with_alpha(0.75), 2.0, 0.85);
            parts.push(connector);
            parts.push(tip_dot);

            // Sample synthesized wave scrolling rightward
            let samples = 180;
            let wave_width = 5.6;
            let mut wave_pts = Vec::with_capacity(samples + 1);
            for i in 0..=samples {
                let s = i as f64 / samples as f64;
                let x = wave_start_x + s * wave_width;
                let local_t = t - s * TAU * 1.5;
                let mut y = 0.0;
                for k in 0..terms {
                    let n = (2 * k + 1) as f64;
                    y += 1.45 * (4.0 / (PI * n)) * (n * local_t).sin();
                }
                wave_pts.push(dvec3(x, y, 0.0));
            }
            let wave = VMobject::from_path(BezierPath::from_subpaths(vec![
                rusthim::plot::smooth_curve_subpath(&wave_pts),
            ]))
            .with_stroke(TEAL_B, 4.0, 1.0);
            parts.push(wave);

            VGroup::group(parts)
        }
    });

    scene.play(
        AnimateValue::new(phase, TAU * 2.0)
            .with_duration(6.0)
            .with_rate_func(RateFunc::Linear),
    );
    scene
}

pub fn complex_warp_scene() -> Scene {
    let mut scene = Scene::new("Conformal Complex Map");
    scene.set_background(Color::from_hex("#0B0E16").unwrap());

    let plane = NumberPlane {
        x_range: (-4.0, 4.0, 0.5),
        y_range: (-3.0, 3.0, 0.5),
        x_length: 8.0,
        y_length: 6.0,
        grid_color: BLUE_C,
        axis_color: WHITE,
    };
    let mut title = MathTex::new_or_fallback(r"f(z) = \frac{z^2}{4}")
        .with_color(YELLOW_B)
        .scaled(1.1);
    title.to_corner(UL, 0.45);
    let title_h = scene.prepare(title);

    let grid_h = scene.prepare(plane.build_subdivided(28));
    let warped = plane.warped(|p| {
        let x = p.x;
        let y = p.y;
        dvec3((x * x - y * y) * 0.25, (2.0 * x * y) * 0.25, 0.0)
    });

    let ring = Circle::new(1.5).with_stroke(GOLD, 5.0, 1.0);
    let ring_h = scene.prepare(ring);
    let mut warped_ring = Circle::new(1.5).with_stroke(RED_B, 5.0, 1.0);
    warped_ring.bake_world_transforms();
    let warped_ring = {
        let mut out = warped_ring;
        for sp in &mut out.path.subpaths {
            for seg in &mut sp.segments {
                let f = |p: DVec3| dvec3((p.x * p.x - p.y * p.y) * 0.25, (2.0 * p.x * p.y) * 0.25, 0.0);
                seg.p0 = f(seg.p0);
                seg.p1 = f(seg.p1);
                seg.p2 = f(seg.p2);
                seg.p3 = f(seg.p3);
            }
        }
        out.bump_geometry();
        out
    };

    scene.play_all(vec![
        Box::new(Create::new(grid_h).with_duration(1.2)),
        Box::new(Create::new(ring_h).with_duration(1.0)),
        Box::new(Write::new(title_h).with_duration(0.9)),
    ]);
    scene.wait(0.3);
    scene.play_all(vec![
        Box::new(Transform::new(grid_h, warped).with_duration(2.2)),
        Box::new(Transform::new(ring_h, warped_ring).with_duration(2.2)),
    ]);
    scene.wait(0.6);
    scene
}

pub fn surface_3d_scene() -> Scene {
    let mut scene = Scene::new("3D Surface & Orbiting Camera");
    scene.set_background(Color::from_hex("#0A0D14").unwrap());
    scene.set_camera_orientation(68.0_f64.to_radians(), -55.0_f64.to_radians(), 0.0);

    let axes3d = ThreeDAxes {
        x_range: (-3.5, 3.5, 1.0),
        y_range: (-3.5, 3.5, 1.0),
        z_range: (-2.0, 2.0, 1.0),
        x_length: 7.0,
        y_length: 7.0,
        z_length: 4.0,
    };
    for m in axes3d.axis_meshes() {
        scene.add_mesh(m);
    }
    for g in axes3d.xy_grid_mesh() {
        scene.add_mesh(g);
    }

    let surf = axes3d
        .plot_surface(
            |x, y| {
                let r = (x * x + y * y).sqrt();
                1.35 * (r * 1.4).cos() * (-0.12 * r * r).exp()
            },
            56,
            56,
            BLUE_E,
            ORANGE,
        )
        .with_opacity(1.0);
    let surf_h = scene.prepare_mesh(surf);

    let torus = Torus::new(0.6, 0.2, 32, 20)
        .with_opacity(1.0)
        .shifted(dvec3(2.2, 2.2, 1.4))
        .with_wireframe(None);
    let torus_h = scene.prepare_mesh(torus);

    let helix = axes3d.plot_parametric_curve_3d(
        |t| dvec3(1.6 * t.cos(), 1.6 * t.sin(), -1.2 + 0.35 * t),
        (0.0, TAU * 1.5),
        120,
        YELLOW,
    );
    let helix_h = scene.prepare(helix);

    // Fixed-in-frame 2D HUD math label in a 3D scene!
    let mut hud = MathTex::new_or_fallback(r"z(x,y) = 1.35 \cos(1.4 r)\,e^{-0.12 r^2}")
        .with_color(WHITE)
        .scaled(0.85)
        .with_fixed_in_frame(true);
    hud.to_corner(UL, 0.45);
    let hud_h = scene.prepare(hud);

    scene.begin_ambient_camera_rotation(0.28, 0.0);
    scene.play_all(vec![
        Box::new(MeshFadeIn::new(surf_h).with_duration(1.2)),
        Box::new(MeshFadeIn::new(torus_h).with_duration(1.2)),
        Box::new(Create::new(helix_h).with_duration(1.5)),
        Box::new(Write::new(hud_h).with_duration(1.1)),
    ]);

    scene.play_all(vec![
        Box::new(MeshRotate::new(torus_h, PI, dvec3(1.0, 0.4, 0.2)).with_duration(2.2)),
        Box::new(
            CameraMove::new()
                .phi(52.0_f64.to_radians())
                .theta(FRAC_PI_2 * 0.4)
                .with_duration(2.2),
        ),
    ]);
    scene.wait(1.2);
    scene.stop_ambient_camera_rotation();
    scene
}

pub fn lorenz_scene() -> Scene {
    let mut scene = Scene::new("Lorenz Strange Attractor");
    scene.set_background(Color::from_hex("#090C12").unwrap());
    scene.set_camera_orientation(72.0_f64.to_radians(), -38.0_f64.to_radians(), 0.0);

    let axes3d = ThreeDAxes {
        x_range: (-25.0, 25.0, 10.0),
        y_range: (-30.0, 30.0, 10.0),
        z_range: (0.0, 50.0, 10.0),
        x_length: 6.5,
        y_length: 6.5,
        z_length: 5.5,
    };
    for m in axes3d.axis_meshes() {
        scene.add_mesh(m);
    }

    let integrate_lorenz = |init: DVec3, steps: usize, dt: f64| -> Vec<DVec3> {
        let sigma = 10.0;
        let rho = 28.0;
        let beta = 8.0 / 3.0;
        let deriv = |p: DVec3| {
            dvec3(
                sigma * (p.y - p.x),
                p.x * (rho - p.z) - p.y,
                p.x * p.y - beta * p.z,
            )
        };
        let mut p = init;
        let mut out = Vec::with_capacity(steps);
        for _ in 0..steps {
            let k1 = deriv(p);
            let k2 = deriv(p + k1 * (0.5 * dt));
            let k3 = deriv(p + k2 * (0.5 * dt));
            let k4 = deriv(p + k3 * dt);
            p += (k1 + k2 * 2.0 + k3 * 2.0 + k4) * (dt / 6.0);
            out.push(axes3d.c2p(p.x, p.y, p.z - 25.0));
        }
        out
    };

    let pts_a = integrate_lorenz(dvec3(0.1, 0.0, 20.0), 1400, 0.012);
    let pts_b = integrate_lorenz(dvec3(0.11, 0.0, 20.0), 1400, 0.012);

    let curve_a = VMobject::from_path(BezierPath::from_subpaths(vec![
        rusthim::plot::smooth_curve_subpath(&pts_a),
    ]))
    .with_stroke(BLUE_B, 2.8, 1.0);

    let curve_b = VMobject::from_path(BezierPath::from_subpaths(vec![
        rusthim::plot::smooth_curve_subpath(&pts_b),
    ]))
    .with_stroke(ORANGE, 2.8, 0.9);

    let mut hud = MathTex::new_or_fallback(
        r"\dot{x}=\sigma(y-x),\;\dot{y}=x(\rho-z)-y,\;\dot{z}=xy-\beta z",
    )
    .with_color(WHITE)
    .scaled(0.68)
    .with_fixed_in_frame(true);
    hud.to_corner(UL, 0.4);

    let a_h = scene.prepare(curve_a);
    let b_h = scene.prepare(curve_b);
    let hud_h = scene.prepare(hud);

    scene.begin_ambient_camera_rotation(0.32, 0.0);
    scene.play_all(vec![
        Box::new(Write::new(hud_h).with_duration(1.0)),
        Box::new(Create::new(a_h).with_duration(4.5).with_rate_func(RateFunc::Linear)),
        Box::new(Create::new(b_h).with_duration(4.5).with_rate_func(RateFunc::Linear)),
    ]);
    scene.wait(1.0);
    scene.stop_ambient_camera_rotation();
    scene
}
