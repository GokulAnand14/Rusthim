// Zero-compile Cramer's Rule visual intuition in 3Blue1Brown style.
// Run instantly from anywhere:
//   rusthim preview examples/cramers_rule.rhai
//   rusthim inspect examples/cramers_rule.rhai --out cramer_storyboard.png
//   rusthim render  examples/cramers_rule.rhai --out cramer.mp4

scene.set_background(hex("#0B0E14"));

// Left stage: clean muted coordinate plane; Right stage: semantic formulas
let ax = Axes(0.0, 6.0, 1.0, 0.0, 6.0, 1.0)
    .with_lengths(6.3, 5.6)
    .with_center(vec2(-2.7, -0.2))
    .with_numbers(true);

let ax_h = scene.prepare(ax.vmobject().with_opacity(0.45));
let o = ax.c2p(0.0, 0.0);

// System: x * c1 + y * c2 = b, with c1 = (2, 1), c2 = (1, 2), b = (5, 4) -> x = 2, y = 1
let p_c1 = ax.c2p(2.0, 1.0);
let p_c2 = ax.c2p(1.0, 2.0);
let p_sum = ax.c2p(3.0, 3.0);
let p_b = ax.c2p(5.0, 4.0);
let p_bc2 = ax.c2p(6.0, 6.0);

let v1_h = scene.prepare(Arrow(o, p_c1).with_color(BLUE_B).with_stroke(BLUE_B, 4.0, 1.0).with_name("axes"));
let v2_h = scene.prepare(Arrow(o, p_c2).with_color(TEAL_B).with_stroke(TEAL_B, 4.0, 1.0).with_name("axes"));
let vb_h = scene.prepare(Arrow(o, p_b).with_color(GOLD).with_stroke(GOLD, 4.5, 1.0).with_name("axes"));

let l_c1 = scene.prepare(
    MathTex("c_1").with_color(BLUE_B).scaled(0.75).moved_to(ax.c2p(2.45, 0.75))
);
let l_c2 = scene.prepare(
    MathTex("c_2").with_color(TEAL_B).scaled(0.75).moved_to(ax.c2p(0.6, 2.45))
);
let l_b = scene.prepare(
    MathTex("b").with_color(GOLD).scaled(0.8).moved_to(ax.c2p(5.25, 4.35))
);

// Beat 1: Intuition — basis-like columns & target vector
scene.play([Create(ax_h).duration(0.8)]);
scene.play([
    Create(v1_h).duration(0.8),
    Create(v2_h).duration(0.8),
    Write(l_c1).duration(0.6),
    Write(l_c2).duration(0.6),
]);
scene.play([
    Create(vb_h).duration(0.9),
    Write(l_b).duration(0.7),
]);
scene.wait(0.4);

// Right panel equations built progressively
let title_h = scene.prepare(
    Text("Cramer's Rule via Area", 34.0)
        .with_color(WHITE)
        .moved_to(vec2(3.6, 3.1))
);
let eq_sys_h = scene.prepare(
    MathTex("x\\,c_1 + y\\,c_2 = b")
        .with_color(GRAY_A)
        .scaled(0.85)
        .moved_to(vec2(3.6, 2.2))
);
scene.play([Write(title_h).duration(0.8), Write(eq_sys_h).duration(0.9)]);
scene.wait(0.4);

// Beat 2: Area of [c1, c2] = det(A)
let area_a = Polygon([o, p_c1, p_sum, p_c2])
    .with_fill(PURPLE, 0.35)
    .with_stroke(PURPLE, 2.5, 0.9)
    .with_name("axes");
let area_a_h = scene.prepare(area_a);

let eq_det_h = scene.prepare(
    MathTex("\\mathrm{Area}(c_1, c_2) = \\det(A) = 3")
        .with_color(PURPLE)
        .scaled(0.72)
        .moved_to(vec2(3.6, 1.15))
);
scene.play([FadeIn(area_a_h).duration(0.9), Write(eq_det_h).duration(0.9)]);
scene.wait(0.5);

// Beat 3: Shear/scale c1 -> x*c1 + y*c2 = b replaces column 1 with b
// Area(b, c2) = Area(x*c1 + y*c2, c2) = x * Area(c1, c2)!
let area_b_h = scene.prepare(
    Polygon([o, p_b, p_bc2, p_c2])
        .with_fill(GOLD, 0.28)
        .with_stroke(YELLOW, 2.8, 0.95)
        .with_name("axes")
);
let eq_shear_h = scene.prepare(
    MathTex("\\mathrm{Area}(b, c_2) = x \\cdot \\det(A) = 6")
        .with_color(GOLD)
        .scaled(0.72)
        .moved_to(vec2(3.6, 0.15))
);
let eq_ans_h = scene.prepare(
    MathTex("x = \\frac{\\det(b, c_2)}{\\det(A)} = \\frac{6}{3} = 2")
        .with_color(TEAL_A)
        .scaled(0.85)
        .moved_to(vec2(3.6, -1.15))
);

// Dim prior parallelogram slightly while revealing the sheared parallelogram & ratio
scene.play([
    FadeIn(area_b_h).duration(1.0),
    Write(eq_shear_h).duration(1.0),
]);
scene.wait(0.4);
scene.play([
    Write(eq_ans_h).duration(1.1),
]);
scene.play([Indicate(eq_ans_h, GOLD).duration(0.9)]);
scene.wait(0.8);
