//! Cubic Bezier geometry, subpaths, path alignment, and directional constants.

use glam::{DMat4, DVec3};

pub const ORIGIN: DVec3 = DVec3::ZERO;
pub const UP: DVec3 = DVec3::Y;
pub const DOWN: DVec3 = DVec3::NEG_Y;
pub const RIGHT: DVec3 = DVec3::X;
pub const LEFT: DVec3 = DVec3::NEG_X;
pub const OUT: DVec3 = DVec3::Z;
pub const IN: DVec3 = DVec3::NEG_Z;

pub const UL: DVec3 = DVec3::new(-1.0, 1.0, 0.0);
pub const UR: DVec3 = DVec3::new(1.0, 1.0, 0.0);
pub const DL: DVec3 = DVec3::new(-1.0, -1.0, 0.0);
pub const DR: DVec3 = DVec3::new(1.0, -1.0, 0.0);

pub const DEFAULT_BUFF: f64 = 0.25;

/// Axis-aligned bounding box in 3D world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    pub min: DVec3,
    pub max: DVec3,
}

impl BoundingBox {
    pub const EMPTY: Self = Self {
        min: DVec3::splat(f64::INFINITY),
        max: DVec3::splat(f64::NEG_INFINITY),
    };

    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y || self.min.z > self.max.z
    }

    pub fn include_point(&mut self, p: DVec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub fn center(&self) -> DVec3 {
        if self.is_empty() {
            DVec3::ZERO
        } else {
            (self.min + self.max) * 0.5
        }
    }

    pub fn size(&self) -> DVec3 {
        if self.is_empty() {
            DVec3::ZERO
        } else {
            self.max - self.min
        }
    }

    pub fn width(&self) -> f64 {
        self.size().x
    }

    pub fn height(&self) -> f64 {
        self.size().y
    }

    pub fn depth(&self) -> f64 {
        self.size().z
    }

    /// Returns the point on the bounding box along `direction` (e.g. `UP`, `UR`, `LEFT`).
    pub fn critical_point(&self, direction: DVec3) -> DVec3 {
        if self.is_empty() {
            return DVec3::ZERO;
        }
        let c = self.center();
        let half = self.size() * 0.5;
        let pick = |axis: f64, center_val: f64, half_val: f64| -> f64 {
            if axis > 1e-9 {
                center_val + half_val
            } else if axis < -1e-9 {
                center_val - half_val
            } else {
                center_val
            }
        };
        DVec3::new(
            pick(direction.x, c.x, half.x),
            pick(direction.y, c.y, half.y),
            pick(direction.z, c.z, half.z),
        )
    }
}

/// A 3D cubic Bezier curve segment with start `p0`, handles `p1`, `p2`, and end `p3`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub p0: DVec3,
    pub p1: DVec3,
    pub p2: DVec3,
    pub p3: DVec3,
}

impl CubicBezier {
    pub const fn new(p0: DVec3, p1: DVec3, p2: DVec3, p3: DVec3) -> Self {
        Self { p0, p1, p2, p3 }
    }

    pub fn line(p0: DVec3, p3: DVec3) -> Self {
        Self {
            p0,
            p1: p0.lerp(p3, 1.0 / 3.0),
            p2: p0.lerp(p3, 2.0 / 3.0),
            p3,
        }
    }

    pub fn from_quadratic(p0: DVec3, q1: DVec3, p2: DVec3) -> Self {
        Self {
            p0,
            p1: p0 + (q1 - p0) * (2.0 / 3.0),
            p2: p2 + (q1 - p2) * (2.0 / 3.0),
            p3: p2,
        }
    }

    pub fn eval(&self, t: f64) -> DVec3 {
        let u = 1.0 - t;
        let uu = u * u;
        let tt = t * t;
        self.p0 * (uu * u)
            + self.p1 * (3.0 * uu * t)
            + self.p2 * (3.0 * u * tt)
            + self.p3 * (tt * t)
    }

    pub fn derivative(&self, t: f64) -> DVec3 {
        let u = 1.0 - t;
        (self.p1 - self.p0) * (3.0 * u * u)
            + (self.p2 - self.p1) * (6.0 * u * t)
            + (self.p3 - self.p2) * (3.0 * t * t)
    }

    /// De Casteljau split at `t in [0, 1]`.
    pub fn split(&self, t: f64) -> (Self, Self) {
        let p01 = self.p0.lerp(self.p1, t);
        let p12 = self.p1.lerp(self.p2, t);
        let p23 = self.p2.lerp(self.p3, t);
        let p012 = p01.lerp(p12, t);
        let p123 = p12.lerp(p23, t);
        let p0123 = p012.lerp(p123, t);
        (
            Self::new(self.p0, p01, p012, p0123),
            Self::new(p0123, p123, p23, self.p3),
        )
    }

    /// Extracts the sub-curve over parameter interval `[a, b]` inside `[0, 1]`.
    pub fn partial(&self, a: f64, b: f64) -> Self {
        let a = a.clamp(0.0, 1.0);
        let b = b.clamp(a, 1.0);
        if a <= 0.0 && b >= 1.0 {
            return *self;
        }
        if (b - a).abs() < 1e-12 {
            let p = self.eval(a);
            return Self::new(p, p, p, p);
        }
        let (_, right) = self.split(a);
        let local_b = ((b - a) / (1.0 - a)).clamp(0.0, 1.0);
        let (mid, _) = right.split(local_b);
        mid
    }

    pub fn lerp(&self, other: &Self, t: f64) -> Self {
        Self {
            p0: self.p0.lerp(other.p0, t),
            p1: self.p1.lerp(other.p1, t),
            p2: self.p2.lerp(other.p2, t),
            p3: self.p3.lerp(other.p3, t),
        }
    }

    pub fn transformed(&self, m: &DMat4) -> Self {
        Self {
            p0: m.transform_point3(self.p0),
            p1: m.transform_point3(self.p1),
            p2: m.transform_point3(self.p2),
            p3: m.transform_point3(self.p3),
        }
    }

    pub fn approx_length(&self) -> f64 {
        let chord = self.p0.distance(self.p3);
        let poly =
            self.p0.distance(self.p1) + self.p1.distance(self.p2) + self.p2.distance(self.p3);
        0.5 * (chord + poly)
    }

    pub fn reverse(&self) -> Self {
        Self::new(self.p3, self.p2, self.p1, self.p0)
    }
}

/// A connected sequence of cubic Bezier curves.
#[derive(Debug, Clone, PartialEq)]
pub struct Subpath {
    pub segments: Vec<CubicBezier>,
    pub closed: bool,
}

impl Subpath {
    pub fn new(segments: Vec<CubicBezier>, closed: bool) -> Self {
        Self { segments, closed }
    }

    pub fn from_polyline(points: &[DVec3], closed: bool) -> Self {
        if points.len() < 2 {
            return Self {
                segments: Vec::new(),
                closed,
            };
        }
        let mut segments = Vec::with_capacity(points.len());
        for w in points.windows(2) {
            segments.push(CubicBezier::line(w[0], w[1]));
        }
        if closed {
            let first = points[0];
            let last = *points.last().unwrap();
            if last.distance_squared(first) > 1e-12 {
                segments.push(CubicBezier::line(last, first));
            }
        }
        Self { segments, closed }
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn len(&self) -> usize {
        self.segments.len()
    }

    pub fn approx_length(&self) -> f64 {
        self.segments.iter().map(|s| s.approx_length()).sum()
    }

    pub fn bounding_box(&self) -> BoundingBox {
        let mut bb = BoundingBox::EMPTY;
        for seg in &self.segments {
            bb.include_point(seg.p0);
            bb.include_point(seg.p1);
            bb.include_point(seg.p2);
            bb.include_point(seg.p3);
        }
        bb
    }

    pub fn transformed(&self, m: &DMat4) -> Self {
        Self {
            segments: self.segments.iter().map(|s| s.transformed(m)).collect(),
            closed: self.closed,
        }
    }

    pub fn partial(&self, a: f64, b: f64) -> Self {
        let n = self.segments.len();
        if n == 0 {
            return self.clone();
        }
        let a = a.clamp(0.0, 1.0);
        let b = b.clamp(a, 1.0);
        if a <= 0.0 && b >= 1.0 {
            return self.clone();
        }
        if (b - a).abs() < 1e-12 {
            return Self {
                segments: Vec::new(),
                closed: false,
            };
        }
        let sa = a * n as f64;
        let sb = b * n as f64;
        let mut out = Vec::new();
        for (i, seg) in self.segments.iter().enumerate() {
            let i0 = i as f64;
            let i1 = i0 + 1.0;
            if sb <= i0 || sa >= i1 {
                continue;
            }
            let local_a = (sa - i0).clamp(0.0, 1.0);
            let local_b = (sb - i0).clamp(0.0, 1.0);
            out.push(seg.partial(local_a, local_b));
        }
        Self {
            segments: out,
            closed: false,
        }
    }

    /// Subdivides segments until `self.segments.len() == target` (preserving geometry exactly).
    pub fn subdivided_to(&self, target: usize) -> Self {
        if self.segments.is_empty() || target <= self.segments.len() {
            return self.clone();
        }
        let n = self.segments.len();
        let extra = target - n;
        let base_splits = extra / n;
        let rem = extra % n;

        let mut out = Vec::with_capacity(target);
        for (idx, seg) in self.segments.iter().enumerate() {
            let parts = 1 + base_splits + usize::from(idx < rem);
            if parts == 1 {
                out.push(*seg);
            } else {
                let mut cur = *seg;
                for k in 0..parts - 1 {
                    let remaining = (parts - k) as f64;
                    let (left, right) = cur.split(1.0 / remaining);
                    out.push(left);
                    cur = right;
                }
                out.push(cur);
            }
        }
        Self {
            segments: out,
            closed: self.closed,
        }
    }

    pub fn lerp(&self, other: &Self, t: f64) -> Self {
        let len = self.segments.len().min(other.segments.len());
        let segments = (0..len)
            .map(|i| self.segments[i].lerp(&other.segments[i], t))
            .collect();
        Self {
            segments,
            closed: if t < 0.5 { self.closed } else { other.closed },
        }
    }

    /// Evaluates point at normalized parameter `alpha in [0, 1]`.
    pub fn point_at_proportion(&self, alpha: f64) -> Option<DVec3> {
        let n = self.segments.len();
        if n == 0 {
            return None;
        }
        let alpha = alpha.clamp(0.0, 1.0);
        let scaled = alpha * n as f64;
        let idx = (scaled.floor() as usize).min(n - 1);
        let local_t = (scaled - idx as f64).clamp(0.0, 1.0);
        Some(self.segments[idx].eval(local_t))
    }
}

/// A collection of cubic Bezier subpaths forming a vector graphic.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BezierPath {
    pub subpaths: Vec<Subpath>,
}

impl BezierPath {
    pub fn new() -> Self {
        Self {
            subpaths: Vec::new(),
        }
    }

    pub fn from_subpaths(subpaths: Vec<Subpath>) -> Self {
        Self { subpaths }
    }

    pub fn is_empty(&self) -> bool {
        self.subpaths.iter().all(|s| s.is_empty())
    }

    pub fn bounding_box(&self) -> BoundingBox {
        let mut bb = BoundingBox::EMPTY;
        for sp in &self.subpaths {
            bb = bb.union(&sp.bounding_box());
        }
        bb
    }

    pub fn transformed(&self, m: &DMat4) -> Self {
        Self {
            subpaths: self.subpaths.iter().map(|s| s.transformed(m)).collect(),
        }
    }

    pub fn transform_in_place(&mut self, m: &DMat4) {
        for sp in &mut self.subpaths {
            for seg in &mut sp.segments {
                *seg = seg.transformed(m);
            }
        }
    }

    pub fn partial(&self, a: f64, b: f64) -> Self {
        let a = a.clamp(0.0, 1.0);
        let b = b.clamp(a, 1.0);
        if a <= 0.0 && b >= 1.0 {
            return self.clone();
        }
        let total_segs: usize = self.subpaths.iter().map(|s| s.len()).sum();
        if total_segs == 0 {
            return self.clone();
        }
        let start_seg = a * total_segs as f64;
        let end_seg = b * total_segs as f64;
        let mut cursor = 0.0;
        let mut out = Vec::new();
        for sp in &self.subpaths {
            let len = sp.len() as f64;
            if len == 0.0 {
                continue;
            }
            let s0 = cursor;
            let s1 = cursor + len;
            cursor = s1;
            if end_seg <= s0 || start_seg >= s1 {
                continue;
            }
            let local_a = ((start_seg - s0) / len).clamp(0.0, 1.0);
            let local_b = ((end_seg - s0) / len).clamp(0.0, 1.0);
            let p = sp.partial(local_a, local_b);
            if !p.is_empty() {
                out.push(p);
            }
        }
        Self { subpaths: out }
    }

    /// Aligns two paths to identical subpath and segment counts for smooth morphing (`Transform`).
    pub fn align_for_morph(a: &Self, b: &Self) -> (Self, Self) {
        let mut sa: Vec<Subpath> = a.subpaths.iter().filter(|s| !s.is_empty()).cloned().collect();
        let mut sb: Vec<Subpath> = b.subpaths.iter().filter(|s| !s.is_empty()).cloned().collect();

        if sa.is_empty() && sb.is_empty() {
            return (Self::new(), Self::new());
        }
        if sa.is_empty() {
            let c = b.bounding_box().center();
            sa.push(Subpath::new(vec![CubicBezier::new(c, c, c, c)], false));
        }
        if sb.is_empty() {
            let c = a.bounding_box().center();
            sb.push(Subpath::new(vec![CubicBezier::new(c, c, c, c)], false));
        }

        // Pad shorter subpath list with degenerate subpaths centered at the last subpath's center.
        let pad = |list: &mut Vec<Subpath>, target: usize| {
            while list.len() < target {
                let idx = list.len() % target.max(1);
                let ref_sp = &list[idx.min(list.len() - 1)];
                let c = ref_sp.bounding_box().center();
                list.push(Subpath::new(vec![CubicBezier::new(c, c, c, c)], false));
            }
        };
        let n = sa.len().max(sb.len());
        pad(&mut sa, n);
        pad(&mut sb, n);

        let mut out_a = Vec::with_capacity(n);
        let mut out_b = Vec::with_capacity(n);
        for (pa, pb) in sa.iter().zip(sb.iter()) {
            let segs = pa.len().max(pb.len());
            out_a.push(pa.subdivided_to(segs));
            out_b.push(pb.subdivided_to(segs));
        }
        (Self::from_subpaths(out_a), Self::from_subpaths(out_b))
    }

    pub fn lerp(&self, other: &Self, t: f64) -> Self {
        let len = self.subpaths.len().min(other.subpaths.len());
        Self {
            subpaths: (0..len)
                .map(|i| self.subpaths[i].lerp(&other.subpaths[i], t))
                .collect(),
        }
    }
}

/// Builder helper for constructing `BezierPath` imperatively.
#[derive(Debug, Default)]
pub struct PathBuilder {
    subpaths: Vec<Subpath>,
    current: Vec<CubicBezier>,
    pen: Option<DVec3>,
    subpath_start: Option<DVec3>,
}

impl PathBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn move_to(&mut self, p: DVec3) -> &mut Self {
        self.finish_open();
        self.pen = Some(p);
        self.subpath_start = Some(p);
        self
    }

    pub fn line_to(&mut self, p: DVec3) -> &mut Self {
        let start = self.pen.unwrap_or(p);
        if self.pen.is_none() {
            self.subpath_start = Some(start);
        }
        if start.distance_squared(p) > 1e-14 {
            self.current.push(CubicBezier::line(start, p));
        }
        self.pen = Some(p);
        self
    }

    pub fn quad_to(&mut self, q1: DVec3, p2: DVec3) -> &mut Self {
        let start = self.pen.unwrap_or(DVec3::ZERO);
        if self.pen.is_none() {
            self.subpath_start = Some(start);
        }
        self.current.push(CubicBezier::from_quadratic(start, q1, p2));
        self.pen = Some(p2);
        self
    }

    pub fn cubic_to(&mut self, c1: DVec3, c2: DVec3, p3: DVec3) -> &mut Self {
        let start = self.pen.unwrap_or(DVec3::ZERO);
        if self.pen.is_none() {
            self.subpath_start = Some(start);
        }
        self.current.push(CubicBezier::new(start, c1, c2, p3));
        self.pen = Some(p3);
        self
    }

    pub fn close(&mut self) -> &mut Self {
        if let (Some(pen), Some(start)) = (self.pen, self.subpath_start) {
            if pen.distance_squared(start) > 1e-12 {
                self.current.push(CubicBezier::line(pen, start));
            }
            if !self.current.is_empty() {
                self.subpaths
                    .push(Subpath::new(std::mem::take(&mut self.current), true));
            }
        }
        self.pen = self.subpath_start;
        self
    }

    fn finish_open(&mut self) {
        if !self.current.is_empty() {
            self.subpaths
                .push(Subpath::new(std::mem::take(&mut self.current), false));
        }
    }

    pub fn build(mut self) -> BezierPath {
        self.finish_open();
        BezierPath::from_subpaths(self.subpaths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_split_preserves_endpoints_and_midpoint() {
        let c = CubicBezier::new(
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.0, 2.0, 0.0),
            DVec3::new(2.0, 2.0, 0.0),
            DVec3::new(2.0, 0.0, 0.0),
        );
        let (l, r) = c.split(0.5);
        assert!((l.p0 - c.p0).length() < 1e-12);
        assert!((r.p3 - c.p3).length() < 1e-12);
        assert!((l.p3 - c.eval(0.5)).length() < 1e-12);
        assert!((l.eval(0.5) - c.eval(0.25)).length() < 1e-12);
        assert!((r.eval(0.5) - c.eval(0.75)).length() < 1e-12);
    }

    #[test]
    fn align_paths_matches_counts() {
        let mut pb1 = PathBuilder::new();
        pb1.move_to(DVec3::ZERO).line_to(RIGHT).line_to(UP).close();
        let p1 = pb1.build();

        let mut pb2 = PathBuilder::new();
        pb2.move_to(DVec3::ZERO).line_to(RIGHT).move_to(UP).line_to(UR);
        let p2 = pb2.build();

        let (a1, a2) = BezierPath::align_for_morph(&p1, &p2);
        assert_eq!(a1.subpaths.len(), a2.subpaths.len());
        for (s1, s2) in a1.subpaths.iter().zip(a2.subpaths.iter()) {
            assert_eq!(s1.len(), s2.len());
        }
    }
}
