//! Coordinate systems (`NumberLine`, `Axes`, `NumberPlane`, `ThreeDAxes`), smooth function plots,
//! areas under curves, Riemann rectangles, and tangent lines.

use glam::DVec3;
use rusthim_core::{
    Arrow, Arrow3D, BLUE, BLUE_D, BezierPath, Color, CubicBezier, DashedLine, GRAY, GRAY_D,
    GREEN_C, Line, Line3D, Mesh3D, PathBuilder, Polygon, RED, Subpath, Surface3D, VGroup, VMobject,
    WHITE, YELLOW,
};
use rusthim_text::Text;

/// Converts a sequence of 3D points into a smooth C1 cubic Bezier subpath using Catmull-Rom tangents.
pub fn smooth_curve_subpath(pts: &[DVec3]) -> Subpath {
    if pts.len() < 2 {
        return Subpath::new(Vec::new(), false);
    }
    if pts.len() == 2 {
        return Subpath::from_polyline(pts, false);
    }
    let n = pts.len();
    let mut segs = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < n { pts[i + 2] } else { pts[n - 1] };
        let c1 = p1 + (p2 - p0) / 6.0;
        let c2 = p2 - (p3 - p1) / 6.0;
        segs.push(CubicBezier::new(p1, c1, c2, p2));
    }
    Subpath::new(segs, false)
}

#[derive(Debug, Clone)]
pub struct NumberLine {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub length: f64,
    pub center: DVec3,
    pub direction: DVec3,
    pub include_ticks: bool,
    pub include_numbers: bool,
    pub include_tip: bool,
    pub tick_size: f64,
    pub color: Color,
}

impl Default for NumberLine {
    fn default() -> Self {
        Self {
            min: -5.0,
            max: 5.0,
            step: 1.0,
            length: 10.0,
            center: DVec3::ZERO,
            direction: DVec3::X,
            include_ticks: true,
            include_numbers: false,
            include_tip: false,
            tick_size: 0.1,
            color: WHITE,
        }
    }
}

impl NumberLine {
    pub fn new(min: f64, max: f64, step: f64) -> Self {
        Self {
            min,
            max,
            step: step.max(1e-6),
            ..Default::default()
        }
    }

    pub fn with_length(mut self, len: f64) -> Self {
        self.length = len.max(0.1);
        self
    }

    pub fn with_numbers(mut self, include: bool) -> Self {
        self.include_numbers = include;
        self
    }

    pub fn with_tip(mut self, include: bool) -> Self {
        self.include_tip = include;
        self
    }

    pub fn n2p(&self, value: f64) -> DVec3 {
        let span = (self.max - self.min).max(1e-9);
        let t = (value - self.min) / span - 0.5;
        let dir = self.direction.normalize_or(DVec3::X);
        self.center + dir * (t * self.length)
    }

    pub fn into_vmobject(&self) -> VMobject {
        let dir = self.direction.normalize_or(DVec3::X);
        let perp = DVec3::new(-dir.y, dir.x, 0.0).normalize_or(DVec3::Y);
        let start = self.n2p(self.min);
        let end = self.n2p(self.max);

        let mut parts = Vec::new();
        let main_line = if self.include_tip {
            Arrow::with_options(start, end, 0.2, 0.0).with_color(self.color)
        } else {
            Line::new(start, end).with_stroke(self.color, 2.5, 1.0)
        };
        parts.push(main_line);

        let count = ((self.max - self.min) / self.step).floor() as i32;
        if self.include_ticks {
            let mut tick_subpaths = Vec::new();
            for i in 0..=count {
                let v = self.min + i as f64 * self.step;
                let p = self.n2p(v);
                tick_subpaths.push(Subpath::from_polyline(
                    &[p - perp * self.tick_size, p + perp * self.tick_size],
                    false,
                ));
            }
            parts.push(
                VMobject::from_path(BezierPath::from_subpaths(tick_subpaths))
                    .with_stroke(self.color, 2.0, 1.0),
            );
        }

        if self.include_numbers {
            for i in 0..=count {
                let v = self.min + i as f64 * self.step;
                if v.abs() < 1e-9 {
                    continue;
                }
                let label_str = if (v - v.round()).abs() < 1e-6 {
                    format!("{}", v.round() as i64)
                } else {
                    format!("{v:.1}")
                };
                let mut txt = Text::with_size(&label_str, 22.0).with_color(self.color);
                txt.move_to(self.n2p(v) - perp * (self.tick_size + 0.24));
                parts.push(txt);
            }
        }

        VGroup::group(parts)
    }
}

#[derive(Debug, Clone)]
pub struct Axes {
    pub x_range: (f64, f64, f64),
    pub y_range: (f64, f64, f64),
    pub x_length: f64,
    pub y_length: f64,
    pub center: DVec3,
    pub include_numbers: bool,
    pub include_tips: bool,
    pub axis_color: Color,
}

impl Default for Axes {
    fn default() -> Self {
        Self {
            x_range: (-5.0, 5.0, 1.0),
            y_range: (-3.0, 3.0, 1.0),
            x_length: 10.0,
            y_length: 5.5,
            center: DVec3::ZERO,
            include_numbers: true,
            include_tips: true,
            axis_color: GRAY,
        }
    }
}

impl Axes {
    pub fn new(x_range: (f64, f64, f64), y_range: (f64, f64, f64)) -> Self {
        Self {
            x_range,
            y_range,
            ..Default::default()
        }
    }

    pub fn with_lengths(mut self, x_len: f64, y_len: f64) -> Self {
        self.x_length = x_len;
        self.y_length = y_len;
        self
    }

    pub fn with_center(mut self, c: DVec3) -> Self {
        self.center = c;
        self
    }

    pub fn with_numbers(mut self, include: bool) -> Self {
        self.include_numbers = include;
        self
    }

    pub fn c2p(&self, x: f64, y: f64) -> DVec3 {
        let tx = (x - self.x_range.0) / (self.x_range.1 - self.x_range.0).max(1e-9) - 0.5;
        let ty = (y - self.y_range.0) / (self.y_range.1 - self.y_range.0).max(1e-9) - 0.5;
        self.center + DVec3::new(tx * self.x_length, ty * self.y_length, 0.0)
    }

    pub fn origin_point(&self) -> DVec3 {
        let ox = 0.0_f64.clamp(self.x_range.0, self.x_range.1);
        let oy = 0.0_f64.clamp(self.y_range.0, self.y_range.1);
        self.c2p(ox, oy)
    }

    pub fn into_vmobject(&self) -> VMobject {
        let orig = self.origin_point();
        let x_line = NumberLine {
            min: self.x_range.0,
            max: self.x_range.1,
            step: self.x_range.2,
            length: self.x_length,
            center: DVec3::new(self.center.x, orig.y, self.center.z),
            direction: DVec3::X,
            include_ticks: true,
            include_numbers: self.include_numbers,
            include_tip: self.include_tips,
            tick_size: 0.09,
            color: self.axis_color,
        };
        let y_line = NumberLine {
            min: self.y_range.0,
            max: self.y_range.1,
            step: self.y_range.2,
            length: self.y_length,
            center: DVec3::new(orig.x, self.center.y, self.center.z),
            direction: DVec3::Y,
            include_ticks: true,
            include_numbers: false,
            include_tip: self.include_tips,
            tick_size: 0.09,
            color: self.axis_color,
        };
        let mut parts = vec![x_line.into_vmobject(), y_line.into_vmobject()];
        if self.include_numbers {
            let count = ((self.y_range.1 - self.y_range.0) / self.y_range.2).floor() as i32;
            for i in 0..=count {
                let v = self.y_range.0 + i as f64 * self.y_range.2;
                if v.abs() < 1e-9 {
                    continue;
                }
                let label_str = if (v - v.round()).abs() < 1e-6 {
                    format!("{}", v.round() as i64)
                } else {
                    format!("{v:.1}")
                };
                let mut txt = Text::with_size(&label_str, 22.0).with_color(self.axis_color);
                txt.move_to(self.c2p(0.0, v) + DVec3::new(-0.34, 0.0, 0.0));
                parts.push(txt);
            }
        }
        VGroup::group(parts)
    }

    pub fn plot<F>(&self, func: F, x_range: Option<(f64, f64)>, samples: usize, color: Color) -> VMobject
    where
        F: Fn(f64) -> f64,
    {
        let (x0, x1) = x_range.unwrap_or((self.x_range.0, self.x_range.1));
        let n = samples.max(4);
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let x = x0 + (x1 - x0) * (i as f64 / n as f64);
            let y = func(x);
            if y.is_finite() {
                pts.push(self.c2p(x, y));
            }
        }
        VMobject::from_path(BezierPath::from_subpaths(vec![smooth_curve_subpath(&pts)]))
            .with_stroke(color, 4.0, 1.0)
    }

    pub fn plot_parametric<F>(
        &self,
        func: F,
        t_range: (f64, f64),
        samples: usize,
        color: Color,
    ) -> VMobject
    where
        F: Fn(f64) -> (f64, f64),
    {
        let n = samples.max(4);
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let t = t_range.0 + (t_range.1 - t_range.0) * (i as f64 / n as f64);
            let (x, y) = func(t);
            if x.is_finite() && y.is_finite() {
                pts.push(self.c2p(x, y));
            }
        }
        VMobject::from_path(BezierPath::from_subpaths(vec![smooth_curve_subpath(&pts)]))
            .with_stroke(color, 4.0, 1.0)
    }

    pub fn get_area<F>(
        &self,
        func: F,
        x_range: (f64, f64),
        samples: usize,
        color: Color,
        opacity: f32,
    ) -> VMobject
    where
        F: Fn(f64) -> f64,
    {
        let (x0, x1) = x_range;
        let n = samples.max(4);
        let mut pb = PathBuilder::new();
        pb.move_to(self.c2p(x0, 0.0));
        let mut curve_pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let x = x0 + (x1 - x0) * (i as f64 / n as f64);
            curve_pts.push(self.c2p(x, func(x)));
        }
        let sp = smooth_curve_subpath(&curve_pts);
        if let Some(first) = sp.segments.first() {
            pb.line_to(first.p0);
        }
        for s in &sp.segments {
            pb.cubic_to(s.p1, s.p2, s.p3);
        }
        pb.line_to(self.c2p(x1, 0.0));
        pb.close();

        VMobject::from_path(pb.build())
            .with_fill(color, opacity)
            .with_stroke(color, 0.0, 0.0)
    }

    pub fn get_riemann_rectangles<F>(
        &self,
        func: F,
        x_range: (f64, f64),
        dx: f64,
        start_color: Color,
        end_color: Color,
        opacity: f32,
    ) -> VMobject
    where
        F: Fn(f64) -> f64,
    {
        let (x0, x1) = x_range;
        let dx = dx.max(1e-3);
        let steps = ((x1 - x0) / dx).round().max(1.0) as usize;
        let mut rects = Vec::with_capacity(steps);
        for i in 0..steps {
            let xl = x0 + i as f64 * dx;
            let xr = (xl + dx).min(x1);
            let y = func(xl);
            let p_bl = self.c2p(xl, 0.0);
            let p_br = self.c2p(xr, 0.0);
            let p_tr = self.c2p(xr, y);
            let p_tl = self.c2p(xl, y);
            let t = if steps > 1 {
                i as f32 / (steps - 1) as f32
            } else {
                0.0
            };
            let col = start_color.lerp(end_color, t);
            rects.push(
                Polygon::new(&[p_bl, p_br, p_tr, p_tl])
                    .with_fill(col, opacity)
                    .with_stroke(WHITE, 1.0, 0.85),
            );
        }
        VGroup::group(rects)
    }

    pub fn get_vertical_line(&self, x: f64, y: f64, color: Color) -> VMobject {
        DashedLine::new(self.c2p(x, 0.0), self.c2p(x, y), 0.1, 0.45)
            .with_stroke(color, 2.5, 1.0)
    }

    pub fn get_tangent_line<F>(&self, func: F, x: f64, length: f64, color: Color) -> VMobject
    where
        F: Fn(f64) -> f64,
    {
        let h = 1e-4;
        let y = func(x);
        let slope = (func(x + h) - func(x - h)) / (2.0 * h);
        let p = self.c2p(x, y);
        let p_dx = self.c2p(x + 1.0, y + slope);
        let dir = (p_dx - p).normalize_or(DVec3::X);
        Line::new(p - dir * (length * 0.5), p + dir * (length * 0.5))
            .with_stroke(color, 3.5, 1.0)
    }
}

/// 2D background coordinate grid (`NumberPlane`) supporting nonlinear warping!
#[derive(Debug, Clone)]
pub struct NumberPlane {
    pub x_range: (f64, f64, f64),
    pub y_range: (f64, f64, f64),
    pub x_length: f64,
    pub y_length: f64,
    pub grid_color: Color,
    pub axis_color: Color,
}

impl Default for NumberPlane {
    fn default() -> Self {
        Self {
            x_range: (-7.0, 7.0, 1.0),
            y_range: (-4.0, 4.0, 1.0),
            x_length: 14.0,
            y_length: 8.0,
            grid_color: BLUE_D,
            axis_color: WHITE,
        }
    }
}

impl NumberPlane {
    pub fn into_vmobject(&self) -> VMobject {
        self.build_subdivided(16)
    }

    /// Subdivides grid lines so nonlinear coordinate warps (e.g. `z -> z^2`) curve smoothly!
    pub fn build_subdivided(&self, samples_per_line: usize) -> VMobject {
        let ax = Axes {
            x_range: self.x_range,
            y_range: self.y_range,
            x_length: self.x_length,
            y_length: self.y_length,
            center: DVec3::ZERO,
            include_numbers: false,
            include_tips: false,
            axis_color: self.axis_color,
        };

        let mut faded_subpaths = Vec::new();
        let mut major_subpaths = Vec::new();
        let samples = samples_per_line.max(2);

        let nx = ((self.x_range.1 - self.x_range.0) / self.x_range.2).round() as i32;
        for i in 0..=nx {
            let x = self.x_range.0 + i as f64 * self.x_range.2;
            let pts: Vec<DVec3> = (0..=samples)
                .map(|k| {
                    let y = self.y_range.0
                        + (self.y_range.1 - self.y_range.0) * (k as f64 / samples as f64);
                    ax.c2p(x, y)
                })
                .collect();
            let sp = Subpath::from_polyline(&pts, false);
            if x.abs() < 1e-6 {
                major_subpaths.push(sp);
            } else {
                faded_subpaths.push(sp);
            }
        }

        let ny = ((self.y_range.1 - self.y_range.0) / self.y_range.2).round() as i32;
        for j in 0..=ny {
            let y = self.y_range.0 + j as f64 * self.y_range.2;
            let pts: Vec<DVec3> = (0..=samples)
                .map(|k| {
                    let x = self.x_range.0
                        + (self.x_range.1 - self.x_range.0) * (k as f64 / samples as f64);
                    ax.c2p(x, y)
                })
                .collect();
            let sp = Subpath::from_polyline(&pts, false);
            if y.abs() < 1e-6 {
                major_subpaths.push(sp);
            } else {
                faded_subpaths.push(sp);
            }
        }

        let grid = VMobject::from_path(BezierPath::from_subpaths(faded_subpaths))
            .with_stroke(self.grid_color, 1.5, 0.45);
        let axes = VMobject::from_path(BezierPath::from_subpaths(major_subpaths))
            .with_stroke(self.axis_color, 2.5, 0.9);
        VGroup::group(vec![grid, axes])
    }

    pub fn warped<F>(&self, warp: F) -> VMobject
    where
        F: Fn(DVec3) -> DVec3,
    {
        let mut plane = self.build_subdivided(24);
        fn warp_mob<F: Fn(DVec3) -> DVec3>(m: &mut VMobject, f: &F) {
            for sp in &mut m.path.subpaths {
                for seg in &mut sp.segments {
                    seg.p0 = f(seg.p0);
                    seg.p1 = f(seg.p1);
                    seg.p2 = f(seg.p2);
                    seg.p3 = f(seg.p3);
                }
            }
            m.bump_geometry();
            for c in &mut m.submobjects {
                warp_mob(c, f);
            }
        }
        warp_mob(&mut plane, &warp);
        plane
    }
}

/// 3D coordinate axes with `Arrow3D` shafts and helper surface/curve plotters.
#[derive(Debug, Clone)]
pub struct ThreeDAxes {
    pub x_range: (f64, f64, f64),
    pub y_range: (f64, f64, f64),
    pub z_range: (f64, f64, f64),
    pub x_length: f64,
    pub y_length: f64,
    pub z_length: f64,
}

impl Default for ThreeDAxes {
    fn default() -> Self {
        Self {
            x_range: (-4.0, 4.0, 1.0),
            y_range: (-4.0, 4.0, 1.0),
            z_range: (-3.0, 3.0, 1.0),
            x_length: 8.0,
            y_length: 8.0,
            z_length: 5.0,
        }
    }
}

impl ThreeDAxes {
    pub fn c2p(&self, x: f64, y: f64, z: f64) -> DVec3 {
        let sx = self.x_length / (self.x_range.1 - self.x_range.0).max(1e-9);
        let sy = self.y_length / (self.y_range.1 - self.y_range.0).max(1e-9);
        let sz = self.z_length / (self.z_range.1 - self.z_range.0).max(1e-9);
        DVec3::new(x * sx, y * sy, z * sz)
    }

    pub fn axis_meshes(&self) -> Vec<Mesh3D> {
        let x0 = self.c2p(self.x_range.0, 0.0, 0.0);
        let x1 = self.c2p(self.x_range.1, 0.0, 0.0);
        let y0 = self.c2p(0.0, self.y_range.0, 0.0);
        let y1 = self.c2p(0.0, self.y_range.1, 0.0);
        let z0 = self.c2p(0.0, 0.0, self.z_range.0);
        let z1 = self.c2p(0.0, 0.0, self.z_range.1);
        vec![
            Arrow3D::new(x0, x1, 0.025, RED),
            Arrow3D::new(y0, y1, 0.025, GREEN_C),
            Arrow3D::new(z0, z1, 0.025, BLUE),
        ]
    }

    /// Optional XY reference grid rendered as subtle 3D lines.
    pub fn xy_grid_mesh(&self) -> Vec<Mesh3D> {
        let mut lines = Vec::new();
        let nx = ((self.x_range.1 - self.x_range.0) / self.x_range.2).round() as i32;
        for i in 0..=nx {
            let x = self.x_range.0 + i as f64 * self.x_range.2;
            if x.abs() < 1e-6 {
                continue;
            }
            lines.push(Line3D::new(
                self.c2p(x, self.y_range.0, 0.0),
                self.c2p(x, self.y_range.1, 0.0),
                0.008,
                GRAY_D,
            ));
        }
        let ny = ((self.y_range.1 - self.y_range.0) / self.y_range.2).round() as i32;
        for j in 0..=ny {
            let y = self.y_range.0 + j as f64 * self.y_range.2;
            if y.abs() < 1e-6 {
                continue;
            }
            lines.push(Line3D::new(
                self.c2p(self.x_range.0, y, 0.0),
                self.c2p(self.x_range.1, y, 0.0),
                0.008,
                GRAY_D,
            ));
        }
        lines
    }

    pub fn plot_surface<F>(
        &self,
        func: F,
        u_res: usize,
        v_res: usize,
        low_color: Color,
        high_color: Color,
    ) -> Mesh3D
    where
        F: Fn(f64, f64) -> f64,
    {
        Surface3D::build_colored(
            (self.x_range.0, self.x_range.1),
            (self.y_range.0, self.y_range.1),
            u_res,
            v_res,
            |x, y| self.c2p(x, y, func(x, y)),
            |x, y, _| {
                let z = func(x, y);
                let t = ((z - self.z_range.0) / (self.z_range.1 - self.z_range.0).max(1e-6))
                    .clamp(0.0, 1.0) as f32;
                low_color.lerp(high_color, t)
            },
        )
    }

    pub fn plot_parametric_curve_3d<F>(
        &self,
        func: F,
        t_range: (f64, f64),
        samples: usize,
        color: Color,
    ) -> VMobject
    where
        F: Fn(f64) -> DVec3,
    {
        let n = samples.max(4);
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let t = t_range.0 + (t_range.1 - t_range.0) * (i as f64 / n as f64);
            let c = func(t);
            pts.push(self.c2p(c.x, c.y, c.z));
        }
        VMobject::from_path(BezierPath::from_subpaths(vec![smooth_curve_subpath(&pts)]))
            .with_stroke(color, 4.0, 1.0)
    }
}

pub fn highlight_dot_on_curve(axes: &Axes, x: f64, y: f64) -> VMobject {
    rusthim_core::Dot::new(axes.c2p(x, y), 0.09).with_fill(YELLOW, 1.0)
}

impl Axes {
    pub fn get_axis_labels(&self, x_label: &str, y_label: &str) -> VMobject {
        let mut xl = Text::with_size(x_label, 28.0).with_color(self.axis_color);
        xl.move_to(self.c2p(self.x_range.1, 0.0) + DVec3::new(0.45, 0.0, 0.0));
        let mut yl = Text::with_size(y_label, 28.0).with_color(self.axis_color);
        yl.move_to(self.c2p(0.0, self.y_range.1) + DVec3::new(0.0, 0.45, 0.0));
        VGroup::group(vec![xl, yl])
    }
}

/// Formatted numeric readout (`DecimalNumber`) suitable for `always_redraw` + `ValueTracker`.
pub struct DecimalNumber;
impl DecimalNumber {
    pub fn new(value: f64, num_decimal_places: usize, font_size: f64, color: Color) -> VMobject {
        let formatted = format!("{value:.prec$}", prec = num_decimal_places);
        Text::with_size(&formatted, font_size).with_color(color)
    }
}

/// Smoothly sampled trajectory (`TracedPath`) over `[t_start, t_end]`, ideal for Lorenz attractors,
/// orbits, and epicycle trails.
pub struct TracedPath;
impl TracedPath {
    pub fn sample<F>(
        t_start: f64,
        t_end: f64,
        samples: usize,
        color: Color,
        stroke_width: f32,
        func: F,
    ) -> VMobject
    where
        F: Fn(f64) -> DVec3,
    {
        if t_end <= t_start + 1e-6 || samples < 2 {
            return VMobject::new();
        }
        let mut pts = Vec::with_capacity(samples + 1);
        for i in 0..=samples {
            let t = t_start + (t_end - t_start) * (i as f64 / samples as f64);
            pts.push(func(t));
        }
        VMobject::from_path(BezierPath::from_subpaths(vec![smooth_curve_subpath(&pts)]))
            .with_stroke(color, stroke_width, 1.0)
    }
}
