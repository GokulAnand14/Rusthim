//! Vector Mobject (`VMobject`) hierarchy, styles, and grouping (`VGroup`).

use std::sync::atomic::{AtomicU64, Ordering};

use glam::{DMat4, DVec3};

use crate::bezier::{BezierPath, BoundingBox, DEFAULT_BUFF, Subpath};
use crate::color::{Color, WHITE};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Unique identifier for a mobject, stable across clones only if explicitly preserved,
/// or freshly allocated per object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MobjectId(pub u64);

impl MobjectId {
    pub fn fresh() -> Self {
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }
}

pub const DEFAULT_STROKE_WIDTH: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobjectStyle {
    pub fill_color: Color,
    pub fill_opacity: f32,
    pub stroke_color: Color,
    pub stroke_opacity: f32,
    /// Stroke width in Manim points (`4.0` ~= 4 px at 1080p).
    pub stroke_width: f32,
    pub partial_start: f32,
    pub partial_end: f32,
    pub draw_stroke_behind_fill: bool,
    pub depth_test: bool,
    pub fixed_in_frame: bool,
}

impl Default for MobjectStyle {
    fn default() -> Self {
        Self {
            fill_color: WHITE,
            fill_opacity: 0.0,
            stroke_color: WHITE,
            stroke_opacity: 1.0,
            stroke_width: DEFAULT_STROKE_WIDTH,
            partial_start: 0.0,
            partial_end: 1.0,
            draw_stroke_behind_fill: false,
            depth_test: true,
            fixed_in_frame: false,
        }
    }
}

impl MobjectStyle {
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            fill_color: self.fill_color.lerp(other.fill_color, t),
            fill_opacity: self.fill_opacity + (other.fill_opacity - self.fill_opacity) * t,
            stroke_color: self.stroke_color.lerp(other.stroke_color, t),
            stroke_opacity: self.stroke_opacity + (other.stroke_opacity - self.stroke_opacity) * t,
            stroke_width: self.stroke_width + (other.stroke_width - self.stroke_width) * t,
            partial_start: self.partial_start + (other.partial_start - self.partial_start) * t,
            partial_end: self.partial_end + (other.partial_end - self.partial_end) * t,
            draw_stroke_behind_fill: if t < 0.5 {
                self.draw_stroke_behind_fill
            } else {
                other.draw_stroke_behind_fill
            },
            depth_test: if t < 0.5 {
                self.depth_test
            } else {
                other.depth_test
            },
            fixed_in_frame: if t < 0.5 {
                self.fixed_in_frame
            } else {
                other.fixed_in_frame
            },
        }
    }
}

/// Vector Mathematical Object (`VMobject`): cubic Bezier geometry + hierarchical transform + style + children.
#[derive(Debug, Clone)]
pub struct VMobject {
    pub id: MobjectId,
    pub name: Option<String>,
    pub path: BezierPath,
    pub transform: DMat4,
    pub style: MobjectStyle,
    pub z_index: f32,
    pub visible: bool,
    pub geometry_version: u64,
    pub fill_version: u64,
    pub submobjects: Vec<VMobject>,
}

impl Default for VMobject {
    fn default() -> Self {
        Self::new()
    }
}

impl VMobject {
    pub fn new() -> Self {
        Self {
            id: MobjectId::fresh(),
            name: None,
            path: BezierPath::new(),
            transform: DMat4::IDENTITY,
            style: MobjectStyle::default(),
            z_index: 0.0,
            visible: true,
            geometry_version: 1,
            fill_version: 1,
            submobjects: Vec::new(),
        }
    }

    pub fn from_path(path: BezierPath) -> Self {
        let mut m = Self::new();
        m.path = path;
        m
    }

    pub fn group(children: Vec<VMobject>) -> Self {
        let mut m = Self::new();
        m.submobjects = children;
        m
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn bump_geometry(&mut self) {
        self.mix_geometry(0x9E37_79B9_7F4A_7C15);
        self.fill_version = self.geometry_version;
    }

    /// Deterministically updates `geometry_version` using a 64-bit SplitMix step on `tag`
    /// (without invalidating `fill_version`, e.g., when only `partial_end` or `stroke_width` changes).
    pub fn mix_geometry(&mut self, tag: u64) {
        let mut z = self.geometry_version.wrapping_add(tag).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        self.geometry_version = z ^ (z >> 31);
    }

    /// Deterministically updates both `geometry_version` and `fill_version` (when Bezier control points change).
    pub fn mix_full_geometry(&mut self, tag: u64) {
        self.mix_geometry(tag);
        self.fill_version = self.geometry_version;
    }

    /// Clones with fresh IDs (useful when duplicating a template mobject into a scene).
    pub fn duplicate(&self) -> Self {
        let mut copy = self.clone();
        copy.reassign_ids();
        copy
    }

    pub fn reassign_ids(&mut self) {
        self.id = MobjectId::fresh();
        for child in &mut self.submobjects {
            child.reassign_ids();
        }
    }

    // --- Style builders ---

    pub fn with_color(mut self, color: Color) -> Self {
        self.set_color(color);
        self
    }

    pub fn set_color(&mut self, color: Color) {
        self.style.stroke_color = color;
        self.style.fill_color = color;
        for c in &mut self.submobjects {
            c.set_color(color);
        }
    }

    pub fn with_fill(mut self, color: Color, opacity: f32) -> Self {
        self.set_fill(color, opacity);
        self
    }

    pub fn set_fill(&mut self, color: Color, opacity: f32) {
        self.style.fill_color = color;
        self.style.fill_opacity = opacity.clamp(0.0, 1.0);
        for c in &mut self.submobjects {
            c.set_fill(color, opacity);
        }
    }

    pub fn with_fill_opacity(mut self, opacity: f32) -> Self {
        self.set_fill_opacity(opacity);
        self
    }

    pub fn set_fill_opacity(&mut self, opacity: f32) {
        self.style.fill_opacity = opacity.clamp(0.0, 1.0);
        for c in &mut self.submobjects {
            c.set_fill_opacity(opacity);
        }
    }

    pub fn with_stroke(mut self, color: Color, width: f32, opacity: f32) -> Self {
        self.set_stroke(color, width, opacity);
        self
    }

    pub fn set_stroke(&mut self, color: Color, width: f32, opacity: f32) {
        if (self.style.stroke_width - width).abs() > 1e-6 {
            self.bump_geometry();
        }
        self.style.stroke_color = color;
        self.style.stroke_width = width.max(0.0);
        self.style.stroke_opacity = opacity.clamp(0.0, 1.0);
        for c in &mut self.submobjects {
            c.set_stroke(color, width, opacity);
        }
    }

    pub fn with_stroke_width(mut self, width: f32) -> Self {
        self.set_stroke_width(width);
        self
    }

    pub fn set_stroke_width(&mut self, width: f32) {
        if (self.style.stroke_width - width).abs() > 1e-6 {
            self.bump_geometry();
        }
        self.style.stroke_width = width.max(0.0);
        for c in &mut self.submobjects {
            c.set_stroke_width(width);
        }
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.set_opacity(opacity);
        self
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        let opacity = opacity.clamp(0.0, 1.0);
        self.style.fill_opacity = opacity;
        self.style.stroke_opacity = opacity;
        for c in &mut self.submobjects {
            c.set_opacity(opacity);
        }
    }

    pub fn scale_opacity(&mut self, factor: f32) {
        let factor = factor.clamp(0.0, 1.0);
        self.style.fill_opacity *= factor;
        self.style.stroke_opacity *= factor;
        for c in &mut self.submobjects {
            c.scale_opacity(factor);
        }
    }

    pub fn set_partial(&mut self, start: f32, end: f32) {
        let s = start.clamp(0.0, 1.0);
        let e = end.clamp(s, 1.0);
        if (self.style.partial_start - s).abs() > 1e-5
            || (self.style.partial_end - e).abs() > 1e-5
        {
            self.style.partial_start = s;
            self.style.partial_end = e;
            self.bump_geometry();
        }
        for c in &mut self.submobjects {
            c.set_partial(s, e);
        }
    }

    pub fn with_z_index(mut self, z: f32) -> Self {
        self.set_z_index(z);
        self
    }

    pub fn set_z_index(&mut self, z: f32) {
        self.z_index = z;
        for c in &mut self.submobjects {
            c.set_z_index(z);
        }
    }

    pub fn set_fixed_in_frame(&mut self, fixed: bool) {
        self.style.fixed_in_frame = fixed;
        self.style.depth_test = !fixed;
        for c in &mut self.submobjects {
            c.set_fixed_in_frame(fixed);
        }
    }

    pub fn with_fixed_in_frame(mut self, fixed: bool) -> Self {
        self.set_fixed_in_frame(fixed);
        self
    }

    // --- Spatial Transforms ---

    pub fn apply_matrix(&mut self, mat: DMat4) {
        self.transform = mat * self.transform;
    }

    pub fn shift(&mut self, delta: DVec3) {
        self.apply_matrix(DMat4::from_translation(delta));
    }

    pub fn shifted(mut self, delta: DVec3) -> Self {
        self.shift(delta);
        self
    }

    pub fn scale(&mut self, factor: f64) {
        self.scale_vec(DVec3::splat(factor));
    }

    pub fn scaled(mut self, factor: f64) -> Self {
        self.scale(factor);
        self
    }

    pub fn scale_about(&mut self, factor: f64, point: DVec3) {
        self.scale_vec_about(DVec3::splat(factor), point);
    }

    pub fn scale_vec(&mut self, factors: DVec3) {
        let center = self.get_center();
        self.scale_vec_about(factors, center);
    }

    pub fn scale_vec_about(&mut self, factors: DVec3, point: DVec3) {
        let m = DMat4::from_translation(point)
            * DMat4::from_scale(factors)
            * DMat4::from_translation(-point);
        self.apply_matrix(m);
    }

    pub fn rotate(&mut self, angle_rad: f64) {
        self.rotate_axis(angle_rad, DVec3::Z);
    }

    pub fn rotated(mut self, angle_rad: f64) -> Self {
        self.rotate(angle_rad);
        self
    }

    pub fn rotate_axis(&mut self, angle_rad: f64, axis: DVec3) {
        let center = self.get_center();
        self.rotate_about(angle_rad, axis, center);
    }

    pub fn rotate_about(&mut self, angle_rad: f64, axis: DVec3, point: DVec3) {
        let axis = axis.normalize_or_zero();
        if axis.length_squared() < 1e-12 {
            return;
        }
        let m = DMat4::from_translation(point)
            * DMat4::from_axis_angle(axis, angle_rad)
            * DMat4::from_translation(-point);
        self.apply_matrix(m);
    }

    pub fn flip(&mut self, axis: DVec3) {
        let center = self.get_center();
        let n = axis.normalize_or_zero();
        if n.length_squared() < 1e-12 {
            return;
        }
        // Reflection across line/plane perpendicular to orthogonal direction; in Manim `flip(UP)` mirrors vertically (negates Y).
        let scale = DVec3::ONE - 2.0 * n.abs();
        let scale = DVec3::new(
            if scale.x < 0.0 { -1.0 } else { 1.0 },
            if scale.y < 0.0 { -1.0 } else { 1.0 },
            if scale.z < 0.0 { -1.0 } else { 1.0 },
        );
        self.scale_vec_about(scale, center);
    }

    pub fn bounding_box(&self) -> BoundingBox {
        self.bounding_box_with_parent(&DMat4::IDENTITY)
    }

    fn bounding_box_with_parent(&self, parent: &DMat4) -> BoundingBox {
        let world = *parent * self.transform;
        let mut bb = if self.path.is_empty() {
            BoundingBox::EMPTY
        } else {
            self.path.transformed(&world).bounding_box()
        };
        for c in &self.submobjects {
            bb = bb.union(&c.bounding_box_with_parent(&world));
        }
        bb
    }

    pub fn get_center(&self) -> DVec3 {
        self.bounding_box().center()
    }

    pub fn get_width(&self) -> f64 {
        self.bounding_box().width()
    }

    pub fn get_height(&self) -> f64 {
        self.bounding_box().height()
    }

    pub fn get_critical_point(&self, direction: DVec3) -> DVec3 {
        self.bounding_box().critical_point(direction)
    }

    pub fn get_top(&self) -> DVec3 {
        self.get_critical_point(DVec3::Y)
    }

    pub fn get_bottom(&self) -> DVec3 {
        self.get_critical_point(DVec3::NEG_Y)
    }

    pub fn get_left(&self) -> DVec3 {
        self.get_critical_point(DVec3::NEG_X)
    }

    pub fn get_right(&self) -> DVec3 {
        self.get_critical_point(DVec3::X)
    }

    pub fn move_to(&mut self, target: DVec3) {
        let delta = target - self.get_center();
        self.shift(delta);
    }

    pub fn moved_to(mut self, target: DVec3) -> Self {
        self.move_to(target);
        self
    }

    pub fn center(&mut self) {
        self.move_to(DVec3::ZERO);
    }

    pub fn set_width(&mut self, width: f64) {
        let w = self.get_width();
        if w > 1e-9 {
            self.scale(width / w);
        }
    }

    pub fn set_height(&mut self, height: f64) {
        let h = self.get_height();
        if h > 1e-9 {
            self.scale(height / h);
        }
    }

    pub fn next_to(&mut self, target: &VMobject, direction: DVec3, buff: f64) {
        let target_pt = target.get_critical_point(direction);
        let self_pt = self.get_critical_point(-direction);
        let dir_norm = direction.normalize_or_zero();
        let delta = target_pt - self_pt + dir_norm * buff;
        self.shift(delta);
    }

    pub fn with_next_to(mut self, target: &VMobject, direction: DVec3, buff: f64) -> Self {
        self.next_to(target, direction, buff);
        self
    }

    pub fn align_to(&mut self, target: &VMobject, direction: DVec3) {
        let target_pt = target.get_critical_point(direction);
        let self_pt = self.get_critical_point(direction);
        let mut delta = DVec3::ZERO;
        if direction.x.abs() > 1e-9 {
            delta.x = target_pt.x - self_pt.x;
        }
        if direction.y.abs() > 1e-9 {
            delta.y = target_pt.y - self_pt.y;
        }
        if direction.z.abs() > 1e-9 {
            delta.z = target_pt.z - self_pt.z;
        }
        self.shift(delta);
    }

    pub fn to_edge(&mut self, edge: DVec3, buff: f64) {
        let frame_half = DVec3::new(14.2222222 / 2.0, 4.0, 0.0);
        let cur = self.get_critical_point(edge);
        let mut delta = DVec3::ZERO;
        if edge.x > 1e-9 {
            delta.x = (frame_half.x - buff) - cur.x;
        } else if edge.x < -1e-9 {
            delta.x = (-frame_half.x + buff) - cur.x;
        }
        if edge.y > 1e-9 {
            delta.y = (frame_half.y - buff) - cur.y;
        } else if edge.y < -1e-9 {
            delta.y = (-frame_half.y + buff) - cur.y;
        }
        self.shift(delta);
    }

    pub fn with_to_edge(mut self, edge: DVec3, buff: f64) -> Self {
        self.to_edge(edge, buff);
        self
    }

    pub fn to_corner(&mut self, corner: DVec3, buff: f64) {
        self.to_edge(corner, buff);
    }

    pub fn arrange(&mut self, direction: DVec3, buff: f64) {
        if self.submobjects.is_empty() {
            return;
        }
        let dir = direction.normalize_or_zero();
        if dir.length_squared() < 1e-12 {
            return;
        }
        let orig_center = self.get_center();
        for i in 1..self.submobjects.len() {
            let (left, right) = self.submobjects.split_at_mut(i);
            let prev = &left[i - 1];
            let curr = &mut right[0];
            let target_pt = prev.get_critical_point(dir);
            let self_pt = curr.get_critical_point(-dir);
            curr.shift(target_pt - self_pt + dir * buff);
        }
        let new_center = self.get_center();
        self.shift(orig_center - new_center);
    }

    pub fn with_arranged(mut self, direction: DVec3, buff: f64) -> Self {
        self.arrange(direction, buff);
        self
    }

    pub fn arrange_in_grid(&mut self, cols: usize, buff_x: f64, buff_y: f64) {
        if self.submobjects.is_empty() || cols == 0 {
            return;
        }
        let orig_center = self.get_center();
        let mut max_w = 0.0_f64;
        let mut max_h = 0.0_f64;
        for c in &self.submobjects {
            let bb = c.bounding_box();
            max_w = max_w.max(bb.width());
            max_h = max_h.max(bb.height());
        }
        let step_x = max_w + buff_x;
        let step_y = max_h + buff_y;
        for (idx, child) in self.submobjects.iter_mut().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            child.move_to(DVec3::new(col as f64 * step_x, -(row as f64) * step_y, 0.0));
        }
        let new_center = self.get_center();
        self.shift(orig_center - new_center);
    }

    /// Bakes `self.transform` into `self.path` and resets `transform` to identity recursively.
    /// Useful before morphing (`Transform`) between arbitrary transformed shapes.
    pub fn bake_world_transforms(&mut self) {
        self.bake_with_parent(&DMat4::IDENTITY);
    }

    fn bake_with_parent(&mut self, parent: &DMat4) {
        let world = *parent * self.transform;
        if !self.path.is_empty() && world != DMat4::IDENTITY {
            self.path.transform_in_place(&world);
            self.bump_geometry();
        }
        self.transform = DMat4::IDENTITY;
        for c in &mut self.submobjects {
            c.bake_with_parent(&world);
        }
    }

    /// Flattens the tree into `(world_transform, &VMobject)` leaf renderables.
    pub fn collect_renderables<'a>(
        &'a self,
        parent: DMat4,
        out: &mut Vec<(DMat4, &'a VMobject)>,
    ) {
        if !self.visible {
            return;
        }
        let world = parent * self.transform;
        if !self.path.is_empty() {
            out.push((world, self));
        }
        for c in &self.submobjects {
            c.collect_renderables(world, out);
        }
    }

    /// Flattens all subpaths in world coordinates into a single `BezierPath`.
    pub fn to_flat_world_path(&self) -> BezierPath {
        let mut subpaths: Vec<Subpath> = Vec::new();
        self.collect_world_subpaths(&DMat4::IDENTITY, &mut subpaths);
        BezierPath::from_subpaths(subpaths)
    }

    fn collect_world_subpaths(&self, parent: &DMat4, out: &mut Vec<Subpath>) {
        let world = *parent * self.transform;
        for sp in &self.path.subpaths {
            out.push(sp.transformed(&world));
        }
        for c in &self.submobjects {
            c.collect_world_subpaths(&world, out);
        }
    }

    pub fn add(&mut self, child: VMobject) {
        self.submobjects.push(child);
    }

    pub fn with_buff_default() -> f64 {
        DEFAULT_BUFF
    }
}

/// Alias matching Manim's `VGroup` ergonomics.
pub type VGroup = VMobject;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bezier::PathBuilder;

    #[test]
    fn hierarchical_bounding_box_and_arrange() {
        let make_sq = || {
            let mut pb = PathBuilder::new();
            pb.move_to(DVec3::new(-0.5, -0.5, 0.0))
                .line_to(DVec3::new(0.5, -0.5, 0.0))
                .line_to(DVec3::new(0.5, 0.5, 0.0))
                .line_to(DVec3::new(-0.5, 0.5, 0.0))
                .close();
            VMobject::from_path(pb.build())
        };
        let mut g = VGroup::group(vec![make_sq(), make_sq(), make_sq()]);
        g.arrange(DVec3::X, 0.5);
        assert!((g.get_width() - 4.0).abs() < 1e-6);
        assert!(g.get_center().length() < 1e-6);
    }
}
