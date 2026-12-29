//! Zero-compile Rhai scripting engine for Rusthim scenes (`.rhai`).

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;

use glam::DVec3;
use rhai::{AST, Dynamic, Engine, EvalAltResult, FnPtr, Scope};
use rusthim_anim::{
    AnimateValue, Animation, CameraMove, Circumscribe, Create, FadeIn, FadeOut, Flash,
    GrowFromCenter, Indicate, MHandle, MeshFadeIn, MeshRotate, MeshTransform, MoveTo, Rotate,
    Scale, Scene, Shift, Transform, Uncreate, VHandle, Write,
};
use rusthim_core::*;
use rusthim_plot::{Axes, DecimalNumber, NumberLine, NumberPlane, ThreeDAxes, TracedPath, highlight_dot_on_curve};
use rusthim_text::{MathTex, SVGMobject, Tex, Text};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ScriptError {
    #[error("failed to read script '{0}': {1}")]
    Io(String, #[source] std::io::Error),
    #[error("script compile error: {0}")]
    Compile(String),
    #[error("script runtime error: {0}")]
    Runtime(String),
    #[error("script must either define `fn construct(scene)` or evaluate to a `Scene`")]
    MissingScene,
}

#[derive(Clone)]
pub struct ScriptAnim(pub Box<dyn Animation>);

thread_local! {
    static ACTIVE_CTX: RefCell<Option<(Arc<Engine>, Arc<AST>)>> = const { RefCell::new(None) };
}

#[derive(Clone)]
struct ScriptScene {
    inner: Scene,
    engine: Arc<Engine>,
    ast: Arc<AST>,
}

fn as_f64(v: Dynamic) -> Result<f64, Box<EvalAltResult>> {
    if let Some(f) = v.clone().try_cast::<f64>() {
        Ok(f)
    } else if let Some(i) = v.clone().try_cast::<i64>() {
        Ok(i as f64)
    } else {
        Err(format!("expected number, got {}", v.type_name()).into())
    }
}

fn as_f32(v: Dynamic) -> Result<f32, Box<EvalAltResult>> {
    as_f64(v).map(|x| x as f32)
}

fn as_usize(v: Dynamic) -> Result<usize, Box<EvalAltResult>> {
    if let Some(i) = v.clone().try_cast::<i64>() {
        Ok(i.max(0) as usize)
    } else if let Some(f) = v.clone().try_cast::<f64>() {
        Ok(f.max(0.0) as usize)
    } else {
        Err(format!("expected integer, got {}", v.type_name()).into())
    }
}

fn parse_rate_func(name: &str) -> RateFunc {
    match name.to_ascii_lowercase().as_str() {
        "linear" => RateFunc::Linear,
        "smooth" => RateFunc::Smooth,
        "double_smooth" => RateFunc::DoubleSmooth,
        "rush_into" => RateFunc::RushInto,
        "rush_from" => RateFunc::RushFrom,
        "there_and_back" => RateFunc::ThereAndBack,
        "lingering" => RateFunc::Lingering,
        "ease_out_back" => RateFunc::EaseOutBack,
        _ => RateFunc::Smooth,
    }
}

fn with_duration_anim(mut a: ScriptAnim, dur: f64, rf: Option<RateFunc>) -> ScriptAnim {
    let cur = a.0.clone();
    // Wrap duration override cleanly when built from script helpers.
    struct WrappedAnim {
        inner: Box<dyn Animation>,
        duration: f64,
        rate_func: Option<RateFunc>,
    }
    impl Animation for WrappedAnim {
        fn duration(&self) -> f64 {
            self.duration
        }
        fn rate_func(&self) -> RateFunc {
            self.rate_func.unwrap_or_else(|| self.inner.rate_func())
        }
        fn setup(&mut self, state: &mut rusthim_anim::SceneEvalState) {
            self.inner.setup(state);
        }
        fn apply(&mut self, state: &mut rusthim_anim::SceneEvalState, alpha: f64) {
            self.inner.apply(state, alpha);
        }
        fn finish(&mut self, state: &mut rusthim_anim::SceneEvalState) {
            self.inner.apply(state, self.rate_func().eval(1.0));
        }
        fn clone_box(&self) -> Box<dyn Animation> {
            Box::new(Self {
                inner: self.inner.clone_box(),
                duration: self.duration,
                rate_func: self.rate_func,
            })
        }
    }
    a.0 = Box::new(WrappedAnim {
        inner: cur,
        duration: dur.max(1e-4),
        rate_func: rf,
    });
    a
}

pub fn build_engine() -> Engine {
    let mut engine = Engine::new();
    engine.set_max_expr_depths(128, 128);
    engine.set_max_operations(5_000_000);

    // Core types
    engine.register_type_with_name::<DVec3>("DVec3");
    engine.register_type_with_name::<Color>("Color");
    engine.register_type_with_name::<VMobject>("VMobject");
    engine.register_type_with_name::<Mesh3D>("Mesh3D");
    engine.register_type_with_name::<VHandle>("VHandle");
    engine.register_type_with_name::<MHandle>("MHandle");
    engine.register_type_with_name::<ValueTracker>("ValueTracker");
    engine.register_type_with_name::<NumberLine>("NumberLine");
    engine.register_type_with_name::<Axes>("Axes");
    engine.register_type_with_name::<NumberPlane>("NumberPlane");
    engine.register_type_with_name::<ThreeDAxes>("ThreeDAxes");
    engine.register_type_with_name::<ScriptAnim>("Anim");
    engine.register_type_with_name::<CameraMove>("CameraMove");
    engine.register_type_with_name::<ScriptScene>("Scene");

    // Math helpers
    engine.register_fn("sin", |x: Dynamic| -> Result<f64, Box<EvalAltResult>> { Ok(as_f64(x)?.sin()) });
    engine.register_fn("cos", |x: Dynamic| -> Result<f64, Box<EvalAltResult>> { Ok(as_f64(x)?.cos()) });
    engine.register_fn("tan", |x: Dynamic| -> Result<f64, Box<EvalAltResult>> { Ok(as_f64(x)?.tan()) });
    engine.register_fn("sqrt", |x: Dynamic| -> Result<f64, Box<EvalAltResult>> { Ok(as_f64(x)?.sqrt()) });
    engine.register_fn("exp", |x: Dynamic| -> Result<f64, Box<EvalAltResult>> { Ok(as_f64(x)?.exp()) });
    engine.register_fn("abs", |x: Dynamic| -> Result<f64, Box<EvalAltResult>> { Ok(as_f64(x)?.abs()) });
    engine.register_fn("pow", |a: Dynamic, b: Dynamic| -> Result<f64, Box<EvalAltResult>> {
        Ok(as_f64(a)?.powf(as_f64(b)?))
    });

    // DVec3
    engine.register_fn("dvec3", |x: Dynamic, y: Dynamic, z: Dynamic| -> Result<DVec3, Box<EvalAltResult>> {
        Ok(DVec3::new(as_f64(x)?, as_f64(y)?, as_f64(z)?))
    });
    engine.register_fn("vec3", |x: Dynamic, y: Dynamic, z: Dynamic| -> Result<DVec3, Box<EvalAltResult>> {
        Ok(DVec3::new(as_f64(x)?, as_f64(y)?, as_f64(z)?))
    });
    engine.register_fn("vec2", |x: Dynamic, y: Dynamic| -> Result<DVec3, Box<EvalAltResult>> {
        Ok(DVec3::new(as_f64(x)?, as_f64(y)?, 0.0))
    });
    engine.register_fn("+", |a: DVec3, b: DVec3| a + b);
    engine.register_fn("-", |a: DVec3, b: DVec3| a - b);
    engine.register_fn("-", |a: DVec3| -a);
    engine.register_fn("*", |a: DVec3, s: Dynamic| -> Result<DVec3, Box<EvalAltResult>> { Ok(a * as_f64(s)?) });
    engine.register_fn("*", |s: Dynamic, a: DVec3| -> Result<DVec3, Box<EvalAltResult>> { Ok(a * as_f64(s)?) });
    engine.register_fn("/", |a: DVec3, s: Dynamic| -> Result<DVec3, Box<EvalAltResult>> { Ok(a / as_f64(s)?) });
    engine.register_get("x", |v: &mut DVec3| v.x);
    engine.register_get("y", |v: &mut DVec3| v.y);
    engine.register_get("z", |v: &mut DVec3| v.z);

    // Colors
    engine.register_fn("hex", |s: &str| -> Result<Color, Box<EvalAltResult>> {
        Color::from_hex(s).map_err(|e| e.to_string().into())
    });
    engine.register_fn("rgb", |r: Dynamic, g: Dynamic, b: Dynamic| -> Result<Color, Box<EvalAltResult>> {
        Ok(Color::rgb(as_f32(r)?, as_f32(g)?, as_f32(b)?))
    });
    engine.register_fn(
        "rgba",
        |r: Dynamic, g: Dynamic, b: Dynamic, a: Dynamic| -> Result<Color, Box<EvalAltResult>> {
            Ok(Color::rgba(as_f32(r)?, as_f32(g)?, as_f32(b)?, as_f32(a)?))
        },
    );
    engine.register_fn("with_alpha", |c: Color, a: Dynamic| -> Result<Color, Box<EvalAltResult>> {
        Ok(c.with_alpha(as_f32(a)?))
    });
    engine.register_fn("lerp", |a: Color, b: Color, t: Dynamic| -> Result<Color, Box<EvalAltResult>> {
        Ok(a.lerp(b, as_f32(t)?))
    });

    // 2D VMobject Constructors
    engine.register_fn("Circle", |r: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(Circle::new(as_f64(r)?))
    });
    engine.register_fn("Dot", |p: DVec3| Dot::default_dot(p));
    engine.register_fn("Dot", |p: DVec3, r: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(Dot::new(p, as_f64(r)?))
    });
    engine.register_fn("Square", |s: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(Square::new(as_f64(s)?))
    });
    engine.register_fn("Rectangle", |w: Dynamic, h: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(Rectangle::new(as_f64(w)?, as_f64(h)?))
    });
    engine.register_fn(
        "RoundedRectangle",
        |w: Dynamic, h: Dynamic, r: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(RoundedRectangle::new(as_f64(w)?, as_f64(h)?, as_f64(r)?))
        },
    );
    engine.register_fn("Triangle", |r: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(Triangle::new(as_f64(r)?))
    });
    engine.register_fn("RegularPolygon", |n: Dynamic, r: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(RegularPolygon::new(as_usize(n)?, as_f64(r)?))
    });
    engine.register_fn("Polygon", |pts: rhai::Array| -> Result<VMobject, Box<EvalAltResult>> {
        let mut verts = Vec::with_capacity(pts.len());
        for p in pts {
            verts.push(
                p.try_cast::<DVec3>()
                    .ok_or_else(|| Box::<EvalAltResult>::from("Polygon expects array of DVec3"))?,
            );
        }
        Ok(Polygon::new(&verts))
    });
    engine.register_fn(
        "Star",
        |n: Dynamic, outer: Dynamic, inner: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(Star::new(as_usize(n)?, as_f64(outer)?, as_f64(inner)?))
        },
    );
    engine.register_fn(
        "Arc",
        |r: Dynamic, start: Dynamic, angle: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(rusthim_core::Arc::new(as_f64(r)?, as_f64(start)?, as_f64(angle)?))
        },
    );
    engine.register_fn(
        "Sector",
        |ri: Dynamic, ro: Dynamic, start: Dynamic, angle: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(Sector::new(as_f64(ri)?, as_f64(ro)?, as_f64(start)?, as_f64(angle)?))
        },
    );
    engine.register_fn("Annulus", |ri: Dynamic, ro: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(Annulus::new(as_f64(ri)?, as_f64(ro)?))
    });
    engine.register_fn("Line", |a: DVec3, b: DVec3| Line::new(a, b));
    engine.register_fn(
        "DashedLine",
        |a: DVec3, b: DVec3, dash: Dynamic, gap: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(DashedLine::new(a, b, as_f64(dash)?, as_f64(gap)?))
        },
    );
    engine.register_fn("Arrow", |a: DVec3, b: DVec3| Arrow::new(a, b));
    engine.register_fn(
        "DoubleArrow",
        |a: DVec3, b: DVec3, tip: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(DoubleArrow::new(a, b, as_f64(tip)?))
        },
    );
    engine.register_fn("Vector", |d: DVec3| Vector::new(d));
    engine.register_fn(
        "Brace",
        |target: &mut VMobject, dir: DVec3, buff: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(Brace::new(target, dir, as_f64(buff)?))
        },
    );
    engine.register_fn(
        "SurroundingRectangle",
        |target: &mut VMobject, buff: Dynamic, c: Color| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(SurroundingRectangle::new(target, as_f64(buff)?, c))
        },
    );
    engine.register_fn(
        "BackgroundRectangle",
        |target: &mut VMobject, buff: Dynamic, c: Color, op: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(BackgroundRectangle::new(target, as_f64(buff)?, c, as_f32(op)?))
        },
    );
    engine.register_fn(
        "Underline",
        |target: &mut VMobject, buff: Dynamic, c: Color| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(Underline::new(target, as_f64(buff)?, c))
        },
    );
    engine.register_fn("Cross", |target: &mut VMobject, c: Color| Cross::new(target, c));
    engine.register_fn("VGroup", |arr: rhai::Array| -> Result<VMobject, Box<EvalAltResult>> {
        let mut children = Vec::with_capacity(arr.len());
        for item in arr {
            children.push(
                item.try_cast::<VMobject>()
                    .ok_or_else(|| Box::<EvalAltResult>::from("VGroup expects array of VMobject"))?,
            );
        }
        Ok(VGroup::group(children))
    });

    // Text / LaTeX / SVG
    engine.register_fn("Text", |s: &str| Text::new(s));
    engine.register_fn("Text", |s: &str, size: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(Text::with_size(s, as_f64(size)?))
    });
    engine.register_fn("MathTex", |tex: &str| MathTex::new_or_fallback(tex));
    engine.register_fn("Tex", |tex: &str| {
        Tex::new(tex).unwrap_or_else(|_| Text::new(tex))
    });
    engine.register_fn("SVG", |s: &str| -> Result<VMobject, Box<EvalAltResult>> {
        if s.trim_start().starts_with('<') {
            SVGMobject::from_str(s).map_err(|e| e.to_string().into())
        } else {
            SVGMobject::from_file(s).map_err(|e| e.to_string().into())
        }
    });
    engine.register_fn(
        "DecimalNumber",
        |val: Dynamic, prec: Dynamic, size: Dynamic, c: Color| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(DecimalNumber::new(as_f64(val)?, as_usize(prec)?, as_f64(size)?, c))
        },
    );

    // VMobject fluent & mutating methods
    engine.register_fn("with_color", |m: VMobject, c: Color| m.with_color(c));
    engine.register_fn("with_fill", |m: VMobject, c: Color, op: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.with_fill(c, as_f32(op)?))
    });
    engine.register_fn("with_fill_opacity", |m: VMobject, op: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.with_fill_opacity(as_f32(op)?))
    });
    engine.register_fn(
        "with_stroke",
        |m: VMobject, c: Color, w: Dynamic, op: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(m.with_stroke(c, as_f32(w)?, as_f32(op)?))
        },
    );
    engine.register_fn("with_stroke_width", |m: VMobject, w: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.with_stroke_width(as_f32(w)?))
    });
    engine.register_fn("with_opacity", |m: VMobject, op: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.with_opacity(as_f32(op)?))
    });
    engine.register_fn("with_z_index", |m: VMobject, z: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.with_z_index(as_f32(z)?))
    });
    engine.register_fn("with_fixed_in_frame", |m: VMobject, f: bool| m.with_fixed_in_frame(f));
    engine.register_fn("with_name", |m: VMobject, n: &str| m.with_name(n));
    engine.register_fn("shifted", |m: VMobject, d: DVec3| m.shifted(d));
    engine.register_fn("scaled", |m: VMobject, s: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.scaled(as_f64(s)?))
    });
    engine.register_fn("rotated", |m: VMobject, a: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.rotated(as_f64(a)?))
    });
    engine.register_fn("moved_to", |m: VMobject, p: DVec3| m.moved_to(p));
    engine.register_fn("with_to_edge", |m: VMobject, e: DVec3, b: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.with_to_edge(e, as_f64(b)?))
    });
    engine.register_fn(
        "with_next_to",
        |m: VMobject, t: VMobject, d: DVec3, b: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
            Ok(m.with_next_to(&t, d, as_f64(b)?))
        },
    );
    engine.register_fn("with_arranged", |m: VMobject, d: DVec3, b: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(m.with_arranged(d, as_f64(b)?))
    });

    engine.register_fn("shift", |m: &mut VMobject, d: DVec3| m.shift(d));
    engine.register_fn("scale", |m: &mut VMobject, s: Dynamic| -> Result<(), Box<EvalAltResult>> {
        m.scale(as_f64(s)?);
        Ok(())
    });
    engine.register_fn("rotate", |m: &mut VMobject, a: Dynamic| -> Result<(), Box<EvalAltResult>> {
        m.rotate(as_f64(a)?);
        Ok(())
    });
    engine.register_fn("move_to", |m: &mut VMobject, p: DVec3| m.move_to(p));
    engine.register_fn("center", |m: &mut VMobject| m.center());
    engine.register_fn("set_width", |m: &mut VMobject, w: Dynamic| -> Result<(), Box<EvalAltResult>> {
        m.set_width(as_f64(w)?);
        Ok(())
    });
    engine.register_fn("set_height", |m: &mut VMobject, h: Dynamic| -> Result<(), Box<EvalAltResult>> {
        m.set_height(as_f64(h)?);
        Ok(())
    });
    engine.register_fn(
        "next_to",
        |m: &mut VMobject, t: VMobject, d: DVec3, b: Dynamic| -> Result<(), Box<EvalAltResult>> {
            m.next_to(&t, d, as_f64(b)?);
            Ok(())
        },
    );
    engine.register_fn("align_to", |m: &mut VMobject, t: VMobject, d: DVec3| {
        m.align_to(&t, d)
    });
    engine.register_fn("to_edge", |m: &mut VMobject, e: DVec3, b: Dynamic| -> Result<(), Box<EvalAltResult>> {
        m.to_edge(e, as_f64(b)?);
        Ok(())
    });
    engine.register_fn("to_corner", |m: &mut VMobject, c: DVec3, b: Dynamic| -> Result<(), Box<EvalAltResult>> {
        m.to_corner(c, as_f64(b)?);
        Ok(())
    });
    engine.register_fn("arrange", |m: &mut VMobject, d: DVec3, b: Dynamic| -> Result<(), Box<EvalAltResult>> {
        m.arrange(d, as_f64(b)?);
        Ok(())
    });
    engine.register_fn(
        "arrange_in_grid",
        |m: &mut VMobject, cols: Dynamic, bx: Dynamic, by: Dynamic| -> Result<(), Box<EvalAltResult>> {
            m.arrange_in_grid(as_usize(cols)?, as_f64(bx)?, as_f64(by)?);
            Ok(())
        },
    );
    engine.register_fn("add_child", |m: &mut VMobject, c: VMobject| m.add(c));
    engine.register_fn("get_center", |m: &mut VMobject| m.get_center());
    engine.register_fn("get_width", |m: &mut VMobject| m.get_width());
    engine.register_fn("get_height", |m: &mut VMobject| m.get_height());
    engine.register_fn("get_top", |m: &mut VMobject| m.get_top());
    engine.register_fn("get_bottom", |m: &mut VMobject| m.get_bottom());
    engine.register_fn("get_left", |m: &mut VMobject| m.get_left());
    engine.register_fn("get_right", |m: &mut VMobject| m.get_right());
    engine.register_fn("sub", |m: &mut VMobject, i: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        let idx = as_usize(i)?;
        m.submobjects
            .get(idx)
            .cloned()
            .ok_or_else(|| format!("submobject index {idx} out of bounds").into())
    });

    // NumberLine & Axes & NumberPlane
    engine.register_fn(
        "NumberLine",
        |min: Dynamic, max: Dynamic, step: Dynamic| -> Result<NumberLine, Box<EvalAltResult>> {
            Ok(NumberLine::new(as_f64(min)?, as_f64(max)?, as_f64(step)?))
        },
    );
    engine.register_fn("with_length", |nl: NumberLine, l: Dynamic| -> Result<NumberLine, Box<EvalAltResult>> {
        Ok(nl.with_length(as_f64(l)?))
    });
    engine.register_fn("with_numbers", |nl: NumberLine, b: bool| nl.with_numbers(b));
    engine.register_fn("with_tip", |nl: NumberLine, b: bool| nl.with_tip(b));
    engine.register_fn("n2p", |nl: &mut NumberLine, v: Dynamic| -> Result<DVec3, Box<EvalAltResult>> {
        Ok(nl.n2p(as_f64(v)?))
    });
    engine.register_fn("vmobject", |nl: &mut NumberLine| nl.into_vmobject());

    engine.register_fn(
        "Axes",
        |x0: Dynamic, x1: Dynamic, xs: Dynamic, y0: Dynamic, y1: Dynamic, ys: Dynamic| -> Result<Axes, Box<EvalAltResult>> {
            Ok(Axes::new(
                (as_f64(x0)?, as_f64(x1)?, as_f64(xs)?),
                (as_f64(y0)?, as_f64(y1)?, as_f64(ys)?),
            ))
        },
    );
    engine.register_fn("with_lengths", |ax: Axes, xl: Dynamic, yl: Dynamic| -> Result<Axes, Box<EvalAltResult>> {
        Ok(ax.with_lengths(as_f64(xl)?, as_f64(yl)?))
    });
    engine.register_fn("with_center", |ax: Axes, c: DVec3| ax.with_center(c));
    engine.register_fn("with_numbers", |ax: Axes, b: bool| ax.with_numbers(b));
    engine.register_fn("c2p", |ax: &mut Axes, x: Dynamic, y: Dynamic| -> Result<DVec3, Box<EvalAltResult>> {
        Ok(ax.c2p(as_f64(x)?, as_f64(y)?))
    });
    engine.register_fn("vmobject", |ax: &mut Axes| ax.into_vmobject().with_name("axes"));
    engine.register_fn("get_axis_labels", |ax: &mut Axes, xl: &str, yl: &str| {
        ax.get_axis_labels(xl, yl)
    });
    engine.register_fn("get_vertical_line", |ax: &mut Axes, x: Dynamic, y: Dynamic, c: Color| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(ax.get_vertical_line(as_f64(x)?, as_f64(y)?, c))
    });
    engine.register_fn("highlight_dot", |ax: &mut Axes, x: Dynamic, y: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(highlight_dot_on_curve(ax, as_f64(x)?, as_f64(y)?))
    });
    engine.register_fn(
        "plot",
        |ctx: rhai::NativeCallContext,
         ax: &mut Axes,
         f: FnPtr,
         x0: Dynamic,
         x1: Dynamic,
         samples: Dynamic,
         c: Color|
         -> Result<VMobject, Box<EvalAltResult>> {
            let x0 = as_f64(x0)?;
            let x1 = as_f64(x1)?;
            let n = as_usize(samples)?;
            Ok(ax
                .plot(
                    |x| f.call_within_context::<f64>(&ctx, (x,)).unwrap_or(0.0),
                    Some((x0, x1)),
                    n,
                    c,
                )
                .with_name("axes"))
        },
    );
    engine.register_fn(
        "get_area",
        |ctx: rhai::NativeCallContext,
         ax: &mut Axes,
         f: FnPtr,
         x0: Dynamic,
         x1: Dynamic,
         samples: Dynamic,
         c: Color,
         op: Dynamic|
         -> Result<VMobject, Box<EvalAltResult>> {
            let x0 = as_f64(x0)?;
            let x1 = as_f64(x1)?;
            let n = as_usize(samples)?;
            let op = as_f32(op)?;
            Ok(ax
                .get_area(
                    |x| f.call_within_context::<f64>(&ctx, (x,)).unwrap_or(0.0),
                    (x0, x1),
                    n,
                    c,
                    op,
                )
                .with_name("axes"))
        },
    );
    engine.register_fn(
        "get_riemann",
        |ctx: rhai::NativeCallContext,
         ax: &mut Axes,
         f: FnPtr,
         x0: Dynamic,
         x1: Dynamic,
         dx: Dynamic,
         c1: Color,
         c2: Color,
         op: Dynamic|
         -> Result<VMobject, Box<EvalAltResult>> {
            let x0 = as_f64(x0)?;
            let x1 = as_f64(x1)?;
            let dx = as_f64(dx)?;
            let op = as_f32(op)?;
            Ok(ax
                .get_riemann_rectangles(
                    |x| f.call_within_context::<f64>(&ctx, (x,)).unwrap_or(0.0),
                    (x0, x1),
                    dx,
                    c1,
                    c2,
                    op,
                )
                .with_name("axes"))
        },
    );
    engine.register_fn(
        "get_tangent",
        |ctx: rhai::NativeCallContext,
         ax: &mut Axes,
         f: FnPtr,
         x: Dynamic,
         len: Dynamic,
         c: Color|
         -> Result<VMobject, Box<EvalAltResult>> {
            let x = as_f64(x)?;
            let len = as_f64(len)?;
            Ok(ax.get_tangent_line(
                |v| f.call_within_context::<f64>(&ctx, (v,)).unwrap_or(0.0),
                x,
                len,
                c,
            ))
        },
    );

    engine.register_fn(
        "NumberPlane",
        |x0: Dynamic, x1: Dynamic, xs: Dynamic, y0: Dynamic, y1: Dynamic, ys: Dynamic| -> Result<NumberPlane, Box<EvalAltResult>> {
            Ok(NumberPlane {
                x_range: (as_f64(x0)?, as_f64(x1)?, as_f64(xs)?),
                y_range: (as_f64(y0)?, as_f64(y1)?, as_f64(ys)?),
                ..Default::default()
            })
        },
    );
    engine.register_fn("vmobject", |np: &mut NumberPlane| np.into_vmobject().with_name("grid"));
    engine.register_fn("build_subdivided", |np: &mut NumberPlane, n: Dynamic| -> Result<VMobject, Box<EvalAltResult>> {
        Ok(np.build_subdivided(as_usize(n)?).with_name("grid"))
    });
    engine.register_fn(
        "warped",
        |ctx: rhai::NativeCallContext, np: &mut NumberPlane, f: FnPtr| -> VMobject {
            np.warped(|p| f.call_within_context::<DVec3>(&ctx, (p,)).unwrap_or(p))
                .with_name("grid")
        },
    );

    // 3D Meshes & ThreeDAxes
    engine.register_fn("Sphere", |r: Dynamic, u: Dynamic, v: Dynamic| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(Sphere::new(as_f64(r)?, as_usize(u)?, as_usize(v)?))
    });
    engine.register_fn("Torus", |rmaj: Dynamic, rmin: Dynamic, u: Dynamic, v: Dynamic| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(Torus::new(as_f64(rmaj)?, as_f64(rmin)?, as_usize(u)?, as_usize(v)?))
    });
    engine.register_fn("Cube", |s: Dynamic| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(Cube::new(as_f64(s)?))
    });
    engine.register_fn("Prism", |dim: DVec3| Prism::new(dim));
    engine.register_fn("Cylinder", |r: Dynamic, h: Dynamic, res: Dynamic| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(Cylinder::new(as_f64(r)?, as_f64(h)?, as_usize(res)?))
    });
    engine.register_fn("Cone", |r: Dynamic, h: Dynamic, res: Dynamic| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(Cone::new(as_f64(r)?, as_f64(h)?, as_usize(res)?))
    });
    engine.register_fn("Line3D", |a: DVec3, b: DVec3, th: Dynamic, c: Color| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(Line3D::new(a, b, as_f64(th)?, c))
    });
    engine.register_fn("Arrow3D", |a: DVec3, b: DVec3, th: Dynamic, c: Color| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(Arrow3D::new(a, b, as_f64(th)?, c))
    });
    engine.register_fn(
        "Surface3D",
        |ctx: rhai::NativeCallContext,
         u0: Dynamic,
         u1: Dynamic,
         v0: Dynamic,
         v1: Dynamic,
         ur: Dynamic,
         vr: Dynamic,
         f: FnPtr|
         -> Result<Mesh3D, Box<EvalAltResult>> {
            Ok(Surface3D::build(
                (as_f64(u0)?, as_f64(u1)?),
                (as_f64(v0)?, as_f64(v1)?),
                as_usize(ur)?,
                as_usize(vr)?,
                |u, v| f.call_within_context::<DVec3>(&ctx, (u, v)).unwrap_or(DVec3::ZERO),
            ))
        },
    );
    engine.register_fn("with_color", |m: Mesh3D, c: Color| m.with_color(c));
    engine.register_fn("with_opacity", |m: Mesh3D, o: Dynamic| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(m.with_opacity(as_f32(o)?))
    });
    engine.register_fn("with_wireframe", |m: Mesh3D, c: Color| m.with_wireframe(Some(c)));
    engine.register_fn("no_wireframe", |m: Mesh3D| m.with_wireframe(None));
    engine.register_fn("shifted", |m: Mesh3D, d: DVec3| m.shifted(d));
    engine.register_fn("scaled", |m: Mesh3D, s: Dynamic| -> Result<Mesh3D, Box<EvalAltResult>> {
        Ok(m.scaled(as_f64(s)?))
    });

    engine.register_fn("ThreeDAxes", || ThreeDAxes::default());
    engine.register_fn(
        "ThreeDAxes",
        |x0: Dynamic, x1: Dynamic, y0: Dynamic, y1: Dynamic, z0: Dynamic, z1: Dynamic| -> Result<ThreeDAxes, Box<EvalAltResult>> {
            Ok(ThreeDAxes {
                x_range: (as_f64(x0)?, as_f64(x1)?, 1.0),
                y_range: (as_f64(y0)?, as_f64(y1)?, 1.0),
                z_range: (as_f64(z0)?, as_f64(z1)?, 1.0),
                ..Default::default()
            })
        },
    );
    engine.register_fn(
        "c2p",
        |ax: &mut ThreeDAxes, x: Dynamic, y: Dynamic, z: Dynamic| -> Result<DVec3, Box<EvalAltResult>> {
            Ok(ax.c2p(as_f64(x)?, as_f64(y)?, as_f64(z)?))
        },
    );
    engine.register_fn(
        "plot_surface",
        |ctx: rhai::NativeCallContext,
         ax: &mut ThreeDAxes,
         f: FnPtr,
         ur: Dynamic,
         vr: Dynamic,
         c_low: Color,
         c_high: Color|
         -> Result<Mesh3D, Box<EvalAltResult>> {
            Ok(ax.plot_surface(
                |x, y| f.call_within_context::<f64>(&ctx, (x, y)).unwrap_or(0.0),
                as_usize(ur)?,
                as_usize(vr)?,
                c_low,
                c_high,
            ))
        },
    );
    engine.register_fn(
        "plot_curve_3d",
        |ctx: rhai::NativeCallContext,
         ax: &mut ThreeDAxes,
         f: FnPtr,
         t0: Dynamic,
         t1: Dynamic,
         samples: Dynamic,
         c: Color|
         -> Result<VMobject, Box<EvalAltResult>> {
            Ok(ax.plot_parametric_curve_3d(
                |t| f.call_within_context::<DVec3>(&ctx, (t,)).unwrap_or(DVec3::ZERO),
                (as_f64(t0)?, as_f64(t1)?),
                as_usize(samples)?,
                c,
            ))
        },
    );
    engine.register_fn(
        "TracedPath",
        |ctx: rhai::NativeCallContext,
         t0: Dynamic,
         t1: Dynamic,
         samples: Dynamic,
         c: Color,
         w: Dynamic,
         f: FnPtr|
         -> Result<VMobject, Box<EvalAltResult>> {
            Ok(TracedPath::sample(
                as_f64(t0)?,
                as_f64(t1)?,
                as_usize(samples)?,
                c,
                as_f32(w)?,
                |t| f.call_within_context::<DVec3>(&ctx, (t,)).unwrap_or(DVec3::ZERO),
            ))
        },
    );

    // ValueTracker
    engine.register_fn("get", |vt: &mut ValueTracker| vt.get());
    engine.register_fn("set", |vt: &mut ValueTracker, v: Dynamic| -> Result<(), Box<EvalAltResult>> {
        vt.set(as_f64(v)?);
        Ok(())
    });

    // Animations
    engine.register_fn("Create", |h: VHandle| ScriptAnim(Box::new(Create::new(h))));
    engine.register_fn("Uncreate", |h: VHandle| ScriptAnim(Box::new(Uncreate::new(h))));
    engine.register_fn("Write", |h: VHandle| ScriptAnim(Box::new(Write::new(h))));
    engine.register_fn("FadeIn", |h: VHandle| ScriptAnim(Box::new(FadeIn::new(h))));
    engine.register_fn("FadeIn", |h: VHandle, shift: DVec3| {
        ScriptAnim(Box::new(FadeIn::new(h).with_shift(shift)))
    });
    engine.register_fn("FadeOut", |h: VHandle| ScriptAnim(Box::new(FadeOut::new(h))));
    engine.register_fn("FadeOut", |h: VHandle, shift: DVec3| {
        ScriptAnim(Box::new(FadeOut::new(h).with_shift(shift)))
    });
    engine.register_fn("GrowFromCenter", |h: VHandle| {
        ScriptAnim(Box::new(GrowFromCenter::new(h)))
    });
    engine.register_fn("SpinIn", |h: VHandle| {
        ScriptAnim(Box::new(GrowFromCenter::spin_in(h)))
    });
    engine.register_fn("Shift", |h: VHandle, d: DVec3| ScriptAnim(Box::new(Shift::new(h, d))));
    engine.register_fn("MoveTo", |h: VHandle, p: DVec3| {
        ScriptAnim(Box::new(MoveTo::new(h, p)))
    });
    engine.register_fn("Rotate", |h: VHandle, a: Dynamic| -> Result<ScriptAnim, Box<EvalAltResult>> {
        Ok(ScriptAnim(Box::new(Rotate::new(h, as_f64(a)?))))
    });
    engine.register_fn("Scale", |h: VHandle, s: Dynamic| -> Result<ScriptAnim, Box<EvalAltResult>> {
        Ok(ScriptAnim(Box::new(Scale::new(h, as_f64(s)?))))
    });
    engine.register_fn("Indicate", |h: VHandle| ScriptAnim(Box::new(Indicate::new(h))));
    engine.register_fn("Indicate", |h: VHandle, c: Color| {
        ScriptAnim(Box::new(Indicate::new(h).with_color(c)))
    });
    engine.register_fn("Circumscribe", |h: VHandle| {
        ScriptAnim(Box::new(Circumscribe::new(h)))
    });
    engine.register_fn("Circumscribe", |h: VHandle, c: Color| {
        ScriptAnim(Box::new(Circumscribe::new(h).with_color(c)))
    });
    engine.register_fn("Flash", |h: VHandle| ScriptAnim(Box::new(Flash::on(h))));
    engine.register_fn("Flash", |p: DVec3| ScriptAnim(Box::new(Flash::at(p))));
    engine.register_fn("Transform", |h: VHandle, target: VMobject| {
        ScriptAnim(Box::new(Transform::new(h, target)))
    });
    engine.register_fn("ReplacementTransform", |src: VHandle, dst: VHandle| {
        ScriptAnim(Box::new(Transform::replacement(src, dst)))
    });
    engine.register_fn("AnimateValue", |vt: ValueTracker, target: Dynamic| -> Result<ScriptAnim, Box<EvalAltResult>> {
        Ok(ScriptAnim(Box::new(AnimateValue::new(vt, as_f64(target)?))))
    });
    engine.register_fn("MeshFadeIn", |h: MHandle| ScriptAnim(Box::new(MeshFadeIn::new(h))));
    engine.register_fn("MeshTransform", |h: MHandle, target: Mesh3D| {
        ScriptAnim(Box::new(MeshTransform::new(h, target)))
    });
    engine.register_fn(
        "MeshRotate",
        |h: MHandle, angle: Dynamic, axis: DVec3| -> Result<ScriptAnim, Box<EvalAltResult>> {
            Ok(ScriptAnim(Box::new(MeshRotate::new(h, as_f64(angle)?, axis))))
        },
    );
    engine.register_fn("CameraMove", || CameraMove::new());
    engine.register_fn("phi", |cm: CameraMove, v: Dynamic| -> Result<CameraMove, Box<EvalAltResult>> {
        Ok(cm.phi(as_f64(v)?))
    });
    engine.register_fn("theta", |cm: CameraMove, v: Dynamic| -> Result<CameraMove, Box<EvalAltResult>> {
        Ok(cm.theta(as_f64(v)?))
    });
    engine.register_fn("gamma", |cm: CameraMove, v: Dynamic| -> Result<CameraMove, Box<EvalAltResult>> {
        Ok(cm.gamma(as_f64(v)?))
    });
    engine.register_fn("center", |cm: CameraMove, c: DVec3| cm.center(c));
    engine.register_fn("frame_height", |cm: CameraMove, h: Dynamic| -> Result<CameraMove, Box<EvalAltResult>> {
        Ok(cm.frame_height(as_f64(h)?))
    });
    engine.register_fn("duration", |cm: CameraMove, d: Dynamic| -> Result<ScriptAnim, Box<EvalAltResult>> {
        Ok(ScriptAnim(Box::new(cm.with_duration(as_f64(d)?))))
    });
    engine.register_fn("anim", |cm: CameraMove| ScriptAnim(Box::new(cm)));

    engine.register_fn("duration", |a: ScriptAnim, d: Dynamic| -> Result<ScriptAnim, Box<EvalAltResult>> {
        let dur = as_f64(d)?;
        Ok(with_duration_anim(a, dur, None))
    });
    engine.register_fn("rate", |a: ScriptAnim, name: &str| -> ScriptAnim {
        let dur = a.0.duration();
        with_duration_anim(a, dur, Some(parse_rate_func(name)))
    });

    // Scene methods
    engine.register_fn("Scene", |name: &str| {
        let (eng, ast) = ACTIVE_CTX.with(|c| {
            c.borrow()
                .clone()
                .unwrap_or_else(|| (Arc::new(Engine::new()), Arc::new(AST::empty())))
        });
        ScriptScene {
            inner: Scene::new(name),
            engine: eng,
            ast,
        }
    });
    engine.register_fn("set_background", |s: &mut ScriptScene, c: Color| {
        s.inner.set_background(c);
    });
    engine.register_fn(
        "set_camera_orientation",
        |s: &mut ScriptScene, phi: Dynamic, theta: Dynamic, gamma: Dynamic| -> Result<(), Box<EvalAltResult>> {
            s.inner
                .set_camera_orientation(as_f64(phi)?, as_f64(theta)?, as_f64(gamma)?);
            Ok(())
        },
    );
    engine.register_fn(
        "begin_ambient_camera_rotation",
        |s: &mut ScriptScene, tr: Dynamic, pr: Dynamic| -> Result<(), Box<EvalAltResult>> {
            s.inner
                .begin_ambient_camera_rotation(as_f64(tr)?, as_f64(pr)?);
            Ok(())
        },
    );
    engine.register_fn("stop_ambient_camera_rotation", |s: &mut ScriptScene| {
        s.inner.stop_ambient_camera_rotation();
    });
    engine.register_fn("add", |s: &mut ScriptScene, m: VMobject| s.inner.add(m));
    engine.register_fn("prepare", |s: &mut ScriptScene, m: VMobject| s.inner.prepare(m));
    engine.register_fn("add_mesh", |s: &mut ScriptScene, m: Mesh3D| s.inner.add_mesh(m));
    engine.register_fn("prepare_mesh", |s: &mut ScriptScene, m: Mesh3D| {
        s.inner.prepare_mesh(m)
    });
    engine.register_fn("add_axes_meshes", |s: &mut ScriptScene, ax: ThreeDAxes| {
        for m in ax.axis_meshes() {
            s.inner.add_mesh(m);
        }
    });
    engine.register_fn("add_axes_grid", |s: &mut ScriptScene, ax: ThreeDAxes| {
        for m in ax.xy_grid_mesh() {
            s.inner.add_mesh(m);
        }
    });
    engine.register_fn("register_tracker", |s: &mut ScriptScene, v: Dynamic| -> Result<ValueTracker, Box<EvalAltResult>> {
        Ok(s.inner.register_tracker(as_f64(v)?))
    });
    engine.register_fn("wait", |s: &mut ScriptScene, d: Dynamic| -> Result<(), Box<EvalAltResult>> {
        s.inner.wait(as_f64(d)?);
        Ok(())
    });
    engine.register_fn("play", |s: &mut ScriptScene, a: ScriptAnim| {
        s.inner.play_all(vec![a.0]);
    });
    engine.register_fn("play", |s: &mut ScriptScene, cm: CameraMove| {
        s.inner.play(cm);
    });
    engine.register_fn("play", |s: &mut ScriptScene, arr: rhai::Array| -> Result<(), Box<EvalAltResult>> {
        let mut anims = Vec::with_capacity(arr.len());
        for item in arr {
            if let Some(a) = item.clone().try_cast::<ScriptAnim>() {
                anims.push(a.0);
            } else if let Some(cm) = item.clone().try_cast::<CameraMove>() {
                anims.push(Box::new(cm));
            } else {
                return Err(format!("play([]) expected Anim, got {}", item.type_name()).into());
            }
        }
        s.inner.play_all(anims);
        Ok(())
    });
    engine.register_fn(
        "always_redraw",
        |s: &mut ScriptScene, f: FnPtr| -> VHandle {
            let eng = s.engine.clone();
            let ast = s.ast.clone();
            s.inner.always_redraw(move |t| {
                f.call::<VMobject>(&eng, &ast, (t,))
                    .unwrap_or_else(|e| {
                        eprintln!("[rusthim-script] always_redraw error at t={t:.2}: {e}");
                        VMobject::new()
                    })
            })
        },
    );

    engine
}

fn default_scope() -> Scope<'static> {
    let mut scope = Scope::new();
    scope.push_constant("ORIGIN", ORIGIN);
    scope.push_constant("UP", UP);
    scope.push_constant("DOWN", DOWN);
    scope.push_constant("LEFT", LEFT);
    scope.push_constant("RIGHT", RIGHT);
    scope.push_constant("OUT", OUT);
    scope.push_constant("IN", IN);
    scope.push_constant("UL", UL);
    scope.push_constant("UR", UR);
    scope.push_constant("DL", DL);
    scope.push_constant("DR", DR);

    scope.push_constant("PI", std::f64::consts::PI);
    scope.push_constant("TAU", std::f64::consts::TAU);
    scope.push_constant("DEGREES", std::f64::consts::PI / 180.0);

    scope.push_constant("WHITE", WHITE);
    scope.push_constant("BLACK", BLACK);
    scope.push_constant("TRANSPARENT", TRANSPARENT);
    scope.push_constant("BG_DARK", BG_DARK);
    scope.push_constant("GRAY", GRAY);
    scope.push_constant("GRAY_A", GRAY_A);
    scope.push_constant("GRAY_B", GRAY_B);
    scope.push_constant("GRAY_C", GRAY_C);
    scope.push_constant("GRAY_D", GRAY_D);
    scope.push_constant("GRAY_E", GRAY_E);
    scope.push_constant("BLUE", BLUE);
    scope.push_constant("BLUE_A", BLUE_A);
    scope.push_constant("BLUE_B", BLUE_B);
    scope.push_constant("BLUE_C", BLUE_C);
    scope.push_constant("BLUE_D", BLUE_D);
    scope.push_constant("BLUE_E", BLUE_E);
    scope.push_constant("TEAL", TEAL);
    scope.push_constant("TEAL_A", TEAL_A);
    scope.push_constant("TEAL_B", TEAL_B);
    scope.push_constant("TEAL_C", TEAL_C);
    scope.push_constant("TEAL_D", TEAL_D);
    scope.push_constant("TEAL_E", TEAL_E);
    scope.push_constant("GREEN", GREEN);
    scope.push_constant("GREEN_A", GREEN_A);
    scope.push_constant("GREEN_B", GREEN_B);
    scope.push_constant("GREEN_C", GREEN_C);
    scope.push_constant("GREEN_D", GREEN_D);
    scope.push_constant("GREEN_E", GREEN_E);
    scope.push_constant("YELLOW", YELLOW);
    scope.push_constant("YELLOW_A", YELLOW_A);
    scope.push_constant("YELLOW_B", YELLOW_B);
    scope.push_constant("YELLOW_C", YELLOW_C);
    scope.push_constant("YELLOW_D", YELLOW_D);
    scope.push_constant("YELLOW_E", YELLOW_E);
    scope.push_constant("GOLD", GOLD);
    scope.push_constant("GOLD_A", GOLD_A);
    scope.push_constant("GOLD_B", GOLD_B);
    scope.push_constant("GOLD_C", GOLD_C);
    scope.push_constant("GOLD_D", GOLD_D);
    scope.push_constant("GOLD_E", GOLD_E);
    scope.push_constant("RED", RED);
    scope.push_constant("RED_A", RED_A);
    scope.push_constant("RED_B", RED_B);
    scope.push_constant("RED_C", RED_C);
    scope.push_constant("RED_D", RED_D);
    scope.push_constant("RED_E", RED_E);
    scope.push_constant("MAROON", MAROON);
    scope.push_constant("PURPLE", PURPLE);
    scope.push_constant("PINK", PINK);
    scope.push_constant("ORANGE", ORANGE);
    scope
}

pub fn eval_script_file(path: impl AsRef<Path>) -> Result<Scene, ScriptError> {
    let p = path.as_ref();
    let src = std::fs::read_to_string(p).map_err(|e| ScriptError::Io(p.display().to_string(), e))?;
    let default_name = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Script Scene");
    eval_script_str(&src, default_name)
}

pub fn eval_script_str(source: &str, default_name: &str) -> Result<Scene, ScriptError> {
    let engine = Arc::new(build_engine());
    let ast = Arc::new(
        engine
            .compile(source)
            .map_err(|e| ScriptError::Compile(e.to_string()))?,
    );
    let mut scope = default_scope();
    let init_scene = ScriptScene {
        inner: Scene::new(default_name),
        engine: engine.clone(),
        ast: ast.clone(),
    };
    scope.push("scene", init_scene.clone());

    ACTIVE_CTX.with(|c| *c.borrow_mut() = Some((engine.clone(), ast.clone())));
    let eval_res = engine.eval_ast_with_scope::<Dynamic>(&mut scope, &ast);

    let result = match eval_res {
        Err(e) => Err(ScriptError::Runtime(e.to_string())),
        Ok(val) => {
            if let Some(s) = val.try_cast::<ScriptScene>() {
                Ok(s.inner)
            } else if ast
                .iter_functions()
                .any(|f| f.name == "construct" && f.params.len() == 1)
            {
                let mut s = scope
                    .get_value::<ScriptScene>("scene")
                    .unwrap_or(init_scene);
                match engine.call_fn::<Dynamic>(&mut scope, &ast, "construct", (s.clone(),)) {
                    Err(e) => Err(ScriptError::Runtime(e.to_string())),
                    Ok(ret) => {
                        if let Some(r) = ret.try_cast::<ScriptScene>() {
                            Ok(r.inner)
                        } else if let Some(updated) = scope.get_value::<ScriptScene>("scene") {
                            Ok(updated.inner)
                        } else {
                            s.inner.name = default_name.to_string();
                            Ok(s.inner)
                        }
                    }
                }
            } else if let Some(s) = scope.get_value::<ScriptScene>("scene") {
                if s.inner.total_duration() > 0.002 {
                    Ok(s.inner)
                } else {
                    Err(ScriptError::MissingScene)
                }
            } else {
                Err(ScriptError::MissingScene)
            }
        }
    };
    ACTIVE_CTX.with(|c| *c.borrow_mut() = None);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rhai_script_builds_and_evaluates_scene() {
        let src = r##"
            scene.set_background(hex("#0B0E14"));
            let c = scene.prepare(Circle(1.5).with_fill(BLUE, 0.4).with_stroke(BLUE_B, 4, 1));
            let eq = scene.prepare(Text("Rhai Zero-Compile").with_color(TEAL_A).with_to_edge(UP, 0.5));
            scene.play([Create(c).duration(1.0), Write(eq).duration(1.0)]);
            let vt = scene.register_tracker(0.0);
            let live = scene.always_redraw(|t| Dot(dvec3(vt.get(), 0.0, 0.0), 0.1));
            scene.play(AnimateValue(vt, 2.0).duration(1.0));
        "##;
        let scene = eval_script_str(src, "test_rhai").unwrap();
        assert!((scene.total_duration() - 2.0).abs() < 1e-4);
        let st = scene.evaluate_at(1.5);
        assert!(st.vobjects.iter().any(|v| v.visible));
    }
}
