//! Standard 2D geometric VMobject constructors (Circle, Square, Arrow, Brace, etc.).

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::DVec3;

use crate::bezier::{BezierPath, CubicBezier, PathBuilder, Subpath};
use crate::color::{BLUE, Color, RED, WHITE, YELLOW};
use crate::mobject::VMobject;

/// Constructs a circular arc with cubic Bezier segments (max 45 deg per segment for <0.002% error).
pub fn arc_subpath(
    center: DVec3,
    radius: f64,
    start_angle: f64,
    angle: f64,
    closed: bool,
) -> Subpath {
    let steps = ((angle.abs() / (PI / 4.0)).ceil() as usize).max(1);
    let step_angle = angle / steps as f64;
    let kappa = (4.0 / 3.0) * (step_angle / 4.0).tan();

    let mut segments = Vec::with_capacity(steps);
    for i in 0..steps {
        let a0 = start_angle + i as f64 * step_angle;
        let a1 = a0 + step_angle;
        let p0 = center + DVec3::new(a0.cos(), a0.sin(), 0.0) * radius;
        let p3 = center + DVec3::new(a1.cos(), a1.sin(), 0.0) * radius;
        let t0 = DVec3::new(-a0.sin(), a0.cos(), 0.0);
        let t1 = DVec3::new(-a1.sin(), a1.cos(), 0.0);
        let p1 = p0 + t0 * (kappa * radius);
        let p2 = p3 - t1 * (kappa * radius);
        segments.push(CubicBezier::new(p0, p1, p2, p3));
    }
    Subpath::new(segments, closed)
}

pub struct Circle;
impl Circle {
    pub fn new(radius: f64) -> VMobject {
        let sp = arc_subpath(DVec3::ZERO, radius, 0.0, TAU, true);
        VMobject::from_path(BezierPath::from_subpaths(vec![sp])).with_color(RED)
    }
}

pub struct Dot;
impl Dot {
    pub fn new(point: DVec3, radius: f64) -> VMobject {
        let sp = arc_subpath(DVec3::ZERO, radius, 0.0, TAU, true);
        VMobject::from_path(BezierPath::from_subpaths(vec![sp]))
            .with_fill(WHITE, 1.0)
            .with_stroke(WHITE, 0.0, 0.0)
            .shifted(point)
    }

    pub fn default_dot(point: DVec3) -> VMobject {
        Self::new(point, 0.08)
    }

    pub fn small(point: DVec3) -> VMobject {
        Self::new(point, 0.04)
    }
}

pub struct Arc;
impl Arc {
    pub fn new(radius: f64, start_angle: f64, angle: f64) -> VMobject {
        let sp = arc_subpath(DVec3::ZERO, radius, start_angle, angle, false);
        VMobject::from_path(BezierPath::from_subpaths(vec![sp])).with_color(WHITE)
    }
}

pub struct Sector;
impl Sector {
    pub fn new(inner_radius: f64, outer_radius: f64, start_angle: f64, angle: f64) -> VMobject {
        let mut pb = PathBuilder::new();
        let outer = arc_subpath(DVec3::ZERO, outer_radius, start_angle, angle, false);
        if let Some(first) = outer.segments.first() {
            pb.move_to(first.p0);
        }
        for s in &outer.segments {
            pb.cubic_to(s.p1, s.p2, s.p3);
        }
        if inner_radius <= 1e-9 {
            pb.line_to(DVec3::ZERO);
        } else {
            let inner = arc_subpath(DVec3::ZERO, inner_radius, start_angle + angle, -angle, false);
            if let Some(first) = inner.segments.first() {
                pb.line_to(first.p0);
            }
            for s in &inner.segments {
                pb.cubic_to(s.p1, s.p2, s.p3);
            }
        }
        pb.close();
        VMobject::from_path(pb.build())
            .with_fill(WHITE, 1.0)
            .with_stroke(WHITE, 0.0, 0.0)
    }
}

pub struct Annulus;
impl Annulus {
    pub fn new(inner_radius: f64, outer_radius: f64) -> VMobject {
        let outer = arc_subpath(DVec3::ZERO, outer_radius, 0.0, TAU, true);
        let inner = arc_subpath(DVec3::ZERO, inner_radius, 0.0, -TAU, true);
        VMobject::from_path(BezierPath::from_subpaths(vec![outer, inner]))
            .with_fill(WHITE, 1.0)
            .with_stroke(WHITE, 0.0, 0.0)
    }
}

pub struct Rectangle;
impl Rectangle {
    pub fn new(width: f64, height: f64) -> VMobject {
        let hw = width * 0.5;
        let hh = height * 0.5;
        let pts = [
            DVec3::new(-hw, -hh, 0.0),
            DVec3::new(hw, -hh, 0.0),
            DVec3::new(hw, hh, 0.0),
            DVec3::new(-hw, hh, 0.0),
        ];
        VMobject::from_path(BezierPath::from_subpaths(vec![Subpath::from_polyline(&pts, true)]))
            .with_color(WHITE)
    }
}

pub struct RoundedRectangle;
impl RoundedRectangle {
    pub fn new(width: f64, height: f64, corner_radius: f64) -> VMobject {
        let r = corner_radius.min(width * 0.5).min(height * 0.5).max(0.0);
        if r <= 1e-6 {
            return Rectangle::new(width, height);
        }
        let hw = width * 0.5;
        let hh = height * 0.5;
        let mut pb = PathBuilder::new();
        pb.move_to(DVec3::new(-hw + r, -hh, 0.0));
        pb.line_to(DVec3::new(hw - r, -hh, 0.0));
        for s in arc_subpath(DVec3::new(hw - r, -hh + r, 0.0), r, -FRAC_PI_2, FRAC_PI_2, false).segments {
            pb.cubic_to(s.p1, s.p2, s.p3);
        }
        pb.line_to(DVec3::new(hw, hh - r, 0.0));
        for s in arc_subpath(DVec3::new(hw - r, hh - r, 0.0), r, 0.0, FRAC_PI_2, false).segments {
            pb.cubic_to(s.p1, s.p2, s.p3);
        }
        pb.line_to(DVec3::new(-hw + r, hh, 0.0));
        for s in arc_subpath(DVec3::new(-hw + r, hh - r, 0.0), r, FRAC_PI_2, FRAC_PI_2, false).segments {
            pb.cubic_to(s.p1, s.p2, s.p3);
        }
        pb.line_to(DVec3::new(-hw, -hh + r, 0.0));
        for s in arc_subpath(DVec3::new(-hw + r, -hh + r, 0.0), r, PI, FRAC_PI_2, false).segments {
            pb.cubic_to(s.p1, s.p2, s.p3);
        }
        pb.close();
        VMobject::from_path(pb.build()).with_color(WHITE)
    }
}

pub struct Square;
impl Square {
    pub fn new(side_length: f64) -> VMobject {
        Rectangle::new(side_length, side_length).with_color(BLUE)
    }
}

pub struct Polygon;
impl Polygon {
    pub fn new(vertices: &[DVec3]) -> VMobject {
        VMobject::from_path(BezierPath::from_subpaths(vec![Subpath::from_polyline(
            vertices, true,
        )]))
        .with_color(BLUE)
    }
}

pub struct RegularPolygon;
impl RegularPolygon {
    pub fn new(n: usize, radius: f64) -> VMobject {
        let n = n.max(3);
        let start = if n % 2 == 1 { FRAC_PI_2 } else { PI / 4.0 };
        let pts: Vec<DVec3> = (0..n)
            .map(|i| {
                let a = start + TAU * i as f64 / n as f64;
                DVec3::new(a.cos() * radius, a.sin() * radius, 0.0)
            })
            .collect();
        Polygon::new(&pts)
    }
}

pub struct Triangle;
impl Triangle {
    pub fn new(radius: f64) -> VMobject {
        RegularPolygon::new(3, radius).with_color(YELLOW)
    }
}

pub struct Star;
impl Star {
    pub fn new(n: usize, outer_radius: f64, inner_radius: f64) -> VMobject {
        let n = n.max(3);
        let total = n * 2;
        let mut pts = Vec::with_capacity(total);
        for i in 0..total {
            let r = if i % 2 == 0 { outer_radius } else { inner_radius };
            let a = FRAC_PI_2 + TAU * i as f64 / total as f64;
            pts.push(DVec3::new(a.cos() * r, a.sin() * r, 0.0));
        }
        Polygon::new(&pts).with_color(YELLOW)
    }
}

pub struct Line;
impl Line {
    pub fn new(start: DVec3, end: DVec3) -> VMobject {
        VMobject::from_path(BezierPath::from_subpaths(vec![Subpath::from_polyline(
            &[start, end],
            false,
        )]))
        .with_color(WHITE)
    }
}

pub struct DashedLine;
impl DashedLine {
    pub fn new(start: DVec3, end: DVec3, dash_length: f64, gap_ratio: f64) -> VMobject {
        let total = start.distance(end);
        if total <= 1e-9 || dash_length <= 1e-9 {
            return Line::new(start, end);
        }
        let dir = (end - start) / total;
        let step = dash_length / (1.0 - gap_ratio.clamp(0.05, 0.95));
        let mut subpaths = Vec::new();
        let mut pos = 0.0;
        while pos < total {
            let end_pos = (pos + dash_length).min(total);
            subpaths.push(Subpath::from_polyline(
                &[start + dir * pos, start + dir * end_pos],
                false,
            ));
            pos += step;
        }
        VMobject::from_path(BezierPath::from_subpaths(subpaths)).with_color(WHITE)
    }
}

pub struct Arrow;
impl Arrow {
    pub fn new(start: DVec3, end: DVec3) -> VMobject {
        Self::with_options(start, end, 0.25, 0.0)
    }

    pub fn with_options(start: DVec3, end: DVec3, tip_length: f64, buff: f64) -> VMobject {
        let diff = end - start;
        let len = diff.length();
        if len <= 1e-6 {
            return Line::new(start, end);
        }
        let dir = diff / len;
        let s = start + dir * buff.min(len * 0.4);
        let e = end - dir * buff.min(len * 0.4);
        let actual_len = s.distance(e);
        let tip_len = tip_length.min(actual_len * 0.5);
        let tip_base = e - dir * tip_len;
        let perp = DVec3::new(-dir.y, dir.x, 0.0).normalize_or(DVec3::Y);
        let half_w = tip_len * 0.42;

        let shaft = VMobject::from_path(BezierPath::from_subpaths(vec![Subpath::from_polyline(
            &[s, tip_base + dir * (tip_len * 0.15)],
            false,
        )]))
        .with_color(WHITE);

        let tip = Polygon::new(&[e, tip_base + perp * half_w, tip_base - perp * half_w])
            .with_fill(WHITE, 1.0)
            .with_stroke(WHITE, 0.0, 0.0);

        VMobject::group(vec![shaft, tip])
    }
}

pub struct DoubleArrow;
impl DoubleArrow {
    pub fn new(start: DVec3, end: DVec3, tip_length: f64) -> VMobject {
        let diff = end - start;
        let len = diff.length();
        if len <= 1e-6 {
            return Line::new(start, end);
        }
        let dir = diff / len;
        let tip_len = tip_length.min(len * 0.35);
        let perp = DVec3::new(-dir.y, dir.x, 0.0).normalize_or(DVec3::Y);
        let half_w = tip_len * 0.42;

        let b1 = start + dir * tip_len;
        let b2 = end - dir * tip_len;

        let shaft = Line::new(b1 - dir * (tip_len * 0.15), b2 + dir * (tip_len * 0.15));
        let tip1 = Polygon::new(&[start, b1 + perp * half_w, b1 - perp * half_w])
            .with_fill(WHITE, 1.0)
            .with_stroke(WHITE, 0.0, 0.0);
        let tip2 = Polygon::new(&[end, b2 + perp * half_w, b2 - perp * half_w])
            .with_fill(WHITE, 1.0)
            .with_stroke(WHITE, 0.0, 0.0);

        VMobject::group(vec![shaft, tip1, tip2])
    }
}

pub struct Vector;
impl Vector {
    pub fn new(dir: DVec3) -> VMobject {
        Arrow::new(DVec3::ZERO, dir)
    }

    pub fn colored(dir: DVec3, color: Color) -> VMobject {
        Arrow::new(DVec3::ZERO, dir).with_color(color)
    }
}

pub struct Brace;
impl Brace {
    /// Creates a curly brace along the edge of `target` facing `direction` (e.g., `DOWN`, `RIGHT`, `UP`, `LEFT`).
    pub fn new(target: &VMobject, direction: DVec3, buff: f64) -> VMobject {
        let bb = target.bounding_box();
        let dir = direction.normalize_or(DVec3::NEG_Y);
        let tangent = DVec3::new(-dir.y, dir.x, 0.0);
        let span = if dir.x.abs() > dir.y.abs() {
            bb.height().max(0.4)
        } else {
            bb.width().max(0.4)
        };
        let half = span * 0.5;
        let h = 0.22;

        // Build canonical brace along X with tip pointing UP (+Y), then rotate to face `dir`.
        let mut pb = PathBuilder::new();
        pb.move_to(DVec3::new(-half, 0.0, 0.0));
        pb.cubic_to(
            DVec3::new(-half, h * 0.7, 0.0),
            DVec3::new(-half + 0.15, h * 0.55, 0.0),
            DVec3::new(-half * 0.45, h * 0.55, 0.0),
        );
        pb.cubic_to(
            DVec3::new(-0.12, h * 0.55, 0.0),
            DVec3::new(-0.04, h * 0.75, 0.0),
            DVec3::new(0.0, h, 0.0),
        );
        pb.cubic_to(
            DVec3::new(0.04, h * 0.75, 0.0),
            DVec3::new(0.12, h * 0.55, 0.0),
            DVec3::new(half * 0.45, h * 0.55, 0.0),
        );
        pb.cubic_to(
            DVec3::new(half - 0.15, h * 0.55, 0.0),
            DVec3::new(half, h * 0.7, 0.0),
            DVec3::new(half, 0.0, 0.0),
        );
        let mut brace = VMobject::from_path(pb.build()).with_color(WHITE);
        let angle = dir.y.atan2(dir.x) - FRAC_PI_2;
        if angle.abs() > 1e-6 {
            brace.rotate(angle);
        }
        let _ = tangent;
        brace.next_to(target, dir, buff);
        brace
    }
}

pub struct SurroundingRectangle;
impl SurroundingRectangle {
    pub fn new(target: &VMobject, buff: f64, color: Color) -> VMobject {
        let bb = target.bounding_box();
        Rectangle::new(bb.width() + buff * 2.0, bb.height() + buff * 2.0)
            .with_stroke(color, 3.5, 1.0)
            .moved_to(bb.center())
    }

    pub fn rounded(target: &VMobject, buff: f64, corner_radius: f64, color: Color) -> VMobject {
        let bb = target.bounding_box();
        RoundedRectangle::new(
            bb.width() + buff * 2.0,
            bb.height() + buff * 2.0,
            corner_radius,
        )
        .with_stroke(color, 3.5, 1.0)
        .moved_to(bb.center())
    }
}

pub struct BackgroundRectangle;
impl BackgroundRectangle {
    pub fn new(target: &VMobject, buff: f64, color: Color, opacity: f32) -> VMobject {
        let bb = target.bounding_box();
        Rectangle::new(bb.width() + buff * 2.0, bb.height() + buff * 2.0)
            .with_fill(color, opacity)
            .with_stroke(color, 0.0, 0.0)
            .with_z_index(target.z_index - 0.1)
            .moved_to(bb.center())
    }
}

pub struct Underline;
impl Underline {
    pub fn new(target: &VMobject, buff: f64, color: Color) -> VMobject {
        let bb = target.bounding_box();
        let y = bb.min.y - buff;
        Line::new(DVec3::new(bb.min.x, y, 0.0), DVec3::new(bb.max.x, y, 0.0))
            .with_stroke(color, 3.5, 1.0)
    }
}

pub struct Cross;
impl Cross {
    pub fn new(target: &VMobject, color: Color) -> VMobject {
        let bb = target.bounding_box();
        let l1 = Line::new(
            DVec3::new(bb.min.x, bb.min.y, 0.0),
            DVec3::new(bb.max.x, bb.max.y, 0.0),
        )
        .with_stroke(color, 4.5, 1.0);
        let l2 = Line::new(
            DVec3::new(bb.min.x, bb.max.y, 0.0),
            DVec3::new(bb.max.x, bb.min.y, 0.0),
        )
        .with_stroke(color, 4.5, 1.0);
        VMobject::group(vec![l1, l2])
    }
}
