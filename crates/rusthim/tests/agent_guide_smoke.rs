use rusthim::prelude::*;

#[test]
fn template_a_2d_geometry_and_mathtex_compiles_and_evaluates() {
    let mut scene = Scene::new("Euler Intro");
    scene.set_background(Color::from_hex("#0B0E14").unwrap());

    let circle = scene.prepare(
        Circle::new(1.4)
            .with_fill(BLUE, 0.35)
            .with_stroke(BLUE_B, 4.5, 1.0),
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

    let s = scene.evaluate_at(2.0);
    assert!(s.get_v(circle.0).unwrap().visible);
    assert!(s.get_v(eq_h.0).unwrap().visible);
}

#[test]
fn template_b_reactive_plot_compiles_and_evaluates() {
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
    let live_h = scene.always_redraw({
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
    let s = scene.evaluate_at(3.15);
    assert!(s.get_v(live_h.0).unwrap().visible);
}

#[test]
fn template_c_3d_surface_compiles_and_evaluates() {
    let mut scene = Scene::new("Wave Surface");
    scene.set_camera_orientation(68.0_f64.to_radians(), -50.0_f64.to_radians(), 0.0);

    let axes3d = ThreeDAxes::default();
    for m in axes3d.axis_meshes() {
        scene.add_mesh(m);
    }
    let surf = axes3d
        .plot_surface(|x, y| (x * x + y * y).sqrt().cos(), 24, 24, BLUE_E, ORANGE)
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

    let s = scene.evaluate_at(2.5);
    assert!(s.get_m(surf_h.0).unwrap().visible);
    assert!(s.get_v(hud_h.0).unwrap().visible);
}
