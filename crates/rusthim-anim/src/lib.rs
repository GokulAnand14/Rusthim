//! Animation traits, timeline evaluator, updaters, and Manim-compatible animations.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{DMat4, DVec3};
use rayon::prelude::*;
use rusthim_core::{
    BezierPath, Camera, Color, Line, Mesh3D, MeshGeometry, MobjectId, RateFunc, Rectangle,
    VMobject, ValueTracker, Vertex3D, YELLOW,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VHandle(pub MobjectId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MHandle(pub MobjectId);

/// Mutable evaluation snapshot produced for a specific timestamp `t`.
#[derive(Debug, Clone)]
pub struct SceneEvalState {
    pub vobjects: Vec<VMobject>,
    pub meshes: Vec<Mesh3D>,
    pub camera: Camera,
    pub v_index: HashMap<MobjectId, usize>,
    pub m_index: HashMap<MobjectId, usize>,
}

impl SceneEvalState {
    pub fn get_v(&self, id: MobjectId) -> Option<&VMobject> {
        self.v_index.get(&id).and_then(|&i| self.vobjects.get(i))
    }

    pub fn get_v_mut(&mut self, id: MobjectId) -> Option<&mut VMobject> {
        self.v_index
            .get(&id)
            .copied()
            .and_then(|i| self.vobjects.get_mut(i))
    }

    pub fn get_m(&self, id: MobjectId) -> Option<&Mesh3D> {
        self.m_index.get(&id).and_then(|&i| self.meshes.get(i))
    }

    pub fn get_m_mut(&mut self, id: MobjectId) -> Option<&mut Mesh3D> {
        self.m_index
            .get(&id)
            .copied()
            .and_then(|i| self.meshes.get_mut(i))
    }

    pub fn push_ephemeral_v(&mut self, mut mob: VMobject) -> MobjectId {
        let id = mob.id;
        let idx = self.vobjects.len();
        mob.visible = true;
        self.vobjects.push(mob);
        self.v_index.insert(id, idx);
        id
    }
}

/// Core animation trait. Implementations must be deterministic across `setup -> apply(alpha) -> finish`.
pub trait Animation: Send + Sync {
    fn duration(&self) -> f64;
    fn rate_func(&self) -> RateFunc;
    fn setup(&mut self, _state: &mut SceneEvalState) {}
    fn apply(&mut self, state: &mut SceneEvalState, eased_alpha: f64);
    fn finish(&mut self, state: &mut SceneEvalState) {
        self.apply(state, self.rate_func().eval(1.0));
    }
    /// Clones this animation into a boxed trait object for deterministic replay.
    fn clone_box(&self) -> Box<dyn Animation>;
}

impl Clone for Box<dyn Animation> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

// ============================================================================
// Create / Uncreate / Write
// ============================================================================

#[derive(Debug, Clone)]
pub struct Create {
    pub target: MobjectId,
    pub duration: f64,
    pub rate_func: RateFunc,
    orig_fill_opacities: Vec<f32>,
    orig_stroke_opacities: Vec<f32>,
}

impl Create {
    pub fn new(target: VHandle) -> Self {
        Self {
            target: target.0,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            orig_fill_opacities: Vec::new(),
            orig_stroke_opacities: Vec::new(),
        }
    }

    pub fn with_duration(mut self, duration: f64) -> Self {
        self.duration = duration.max(1e-4);
        self
    }

    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

fn collect_opacities(m: &VMobject, fills: &mut Vec<f32>, strokes: &mut Vec<f32>) {
    fills.push(m.style.fill_opacity);
    strokes.push(m.style.stroke_opacity);
    for c in &m.submobjects {
        collect_opacities(c, fills, strokes);
    }
}

fn apply_create_recursive(
    m: &mut VMobject,
    fills: &[f32],
    strokes: &[f32],
    cursor: &mut usize,
    stroke_end: f32,
    fill_factor: f32,
) {
    let idx = *cursor;
    *cursor += 1;
    let target_fill = fills.get(idx).copied().unwrap_or(0.0);
    let target_stroke = strokes.get(idx).copied().unwrap_or(1.0);
    m.style.fill_opacity = target_fill * fill_factor;
    m.style.stroke_opacity = if stroke_end > 0.001 { target_stroke } else { 0.0 };
    if (m.style.partial_start - 0.0).abs() > 1e-5 || (m.style.partial_end - stroke_end).abs() > 1e-5
    {
        m.style.partial_start = 0.0;
        m.style.partial_end = stroke_end;
        m.mix_geometry((stroke_end.to_bits() as u64) ^ 0xC4EA_7E01);
    }
    for c in &mut m.submobjects {
        apply_create_recursive(c, fills, strokes, cursor, stroke_end, fill_factor);
    }
}

impl Animation for Create {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        self.orig_fill_opacities.clear();
        self.orig_stroke_opacities.clear();
        if let Some(m) = state.get_v_mut(self.target) {
            collect_opacities(m, &mut self.orig_fill_opacities, &mut self.orig_stroke_opacities);
            m.visible = true;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        let a = alpha.clamp(0.0, 1.0) as f32;
        if let Some(m) = state.get_v_mut(self.target) {
            m.visible = true;
            let fill_factor = ((a - 0.5) * 2.0).clamp(0.0, 1.0);
            let mut cursor = 0;
            apply_create_recursive(
                m,
                &self.orig_fill_opacities,
                &self.orig_stroke_opacities,
                &mut cursor,
                a,
                fill_factor,
            );
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct Uncreate {
    inner: Create,
}

impl Uncreate {
    pub fn new(target: VHandle) -> Self {
        Self {
            inner: Create::new(target),
        }
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.inner.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.inner.rate_func = rf;
        self
    }
}

impl Animation for Uncreate {
    fn duration(&self) -> f64 {
        self.inner.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.inner.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        self.inner.setup(state);
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        self.inner.apply(state, 1.0 - alpha);
    }
    fn finish(&mut self, state: &mut SceneEvalState) {
        self.inner.apply(state, 0.0);
        if let Some(m) = state.get_v_mut(self.inner.target) {
            m.visible = false;
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

/// Write animation: staggers stroke drawing and fill reveal across submobjects (ideal for Text & MathTex).
#[derive(Debug, Clone)]
pub struct Write {
    pub target: MobjectId,
    pub duration: f64,
    pub rate_func: RateFunc,
    pub lag_ratio: f64,
    orig_fills: Vec<f32>,
    orig_strokes: Vec<f32>,
    orig_stroke_widths: Vec<f32>,
}

impl Write {
    pub fn new(target: VHandle) -> Self {
        Self {
            target: target.0,
            duration: 1.5,
            rate_func: RateFunc::Linear,
            lag_ratio: 0.12,
            orig_fills: Vec::new(),
            orig_strokes: Vec::new(),
            orig_stroke_widths: Vec::new(),
        }
    }
    pub fn with_duration(mut self, duration: f64) -> Self {
        self.duration = duration.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

fn count_leaves(m: &VMobject) -> usize {
    if m.submobjects.is_empty() {
        1
    } else {
        m.submobjects.iter().map(count_leaves).sum::<usize>().max(1)
    }
}

fn collect_write_orig(
    m: &VMobject,
    fills: &mut Vec<f32>,
    strokes: &mut Vec<f32>,
    widths: &mut Vec<f32>,
) {
    fills.push(m.style.fill_opacity);
    strokes.push(m.style.stroke_opacity);
    widths.push(m.style.stroke_width);
    for c in &m.submobjects {
        collect_write_orig(c, fills, strokes, widths);
    }
}

fn apply_write_recursive(
    m: &mut VMobject,
    fills: &[f32],
    strokes: &[f32],
    widths: &[f32],
    node_idx: &mut usize,
    leaf_idx: &mut usize,
    total_leaves: usize,
    lag_ratio: f64,
    global_alpha: f64,
) {
    let my_node = *node_idx;
    *node_idx += 1;

    if m.submobjects.is_empty() {
        let li = *leaf_idx;
        *leaf_idx += 1;
        let span = 1.0 / (1.0 + lag_ratio * (total_leaves.saturating_sub(1)) as f64);
        let start = li as f64 * lag_ratio * span;
        let local = ((global_alpha - start) / span).clamp(0.0, 1.0) as f32;

        let target_fill = fills.get(my_node).copied().unwrap_or(1.0);
        let target_stroke = strokes.get(my_node).copied().unwrap_or(0.0);
        let target_w = widths.get(my_node).copied().unwrap_or(1.5);

        // Outline trace during [0..0.65], fill fades in [0.45..1.0], temporary outline fades if original stroke was 0.
        let outline_progress = (local / 0.65).clamp(0.0, 1.0);
        let fill_progress = ((local - 0.45) / 0.55).clamp(0.0, 1.0);
        let temp_stroke = if target_stroke < 1e-4 {
            let fade_out = 1.0 - ((local - 0.65) / 0.35).clamp(0.0, 1.0);
            if local > 0.001 { fade_out } else { 0.0 }
        } else {
            target_stroke
        };

        m.style.fill_opacity = target_fill * fill_progress;
        m.style.stroke_opacity = temp_stroke;
        let desired_w = if target_w < 1e-4 { 1.5 } else { target_w };
        if (m.style.stroke_width - desired_w).abs() > 1e-5 {
            m.style.stroke_width = desired_w;
            m.mix_geometry((desired_w.to_bits() as u64) ^ 0x57B0_0001);
        }
        if (m.style.partial_start - 0.0).abs() > 1e-5
            || (m.style.partial_end - outline_progress).abs() > 1e-5
        {
            m.style.partial_start = 0.0;
            m.style.partial_end = outline_progress;
            m.mix_geometry((outline_progress.to_bits() as u64) ^ 0x7A17_E001);
        }
    } else {
        for c in &mut m.submobjects {
            apply_write_recursive(
                c,
                fills,
                strokes,
                widths,
                node_idx,
                leaf_idx,
                total_leaves,
                lag_ratio,
                global_alpha,
            );
        }
    }
}

fn restore_write_recursive(
    m: &mut VMobject,
    fills: &[f32],
    strokes: &[f32],
    widths: &[f32],
    node_idx: &mut usize,
) {
    let idx = *node_idx;
    *node_idx += 1;
    if let Some(&f) = fills.get(idx) {
        m.style.fill_opacity = f;
    }
    if let Some(&s) = strokes.get(idx) {
        m.style.stroke_opacity = s;
    }
    if let Some(&w) = widths.get(idx) {
        if (m.style.stroke_width - w).abs() > 1e-5 {
            m.style.stroke_width = w;
            m.mix_geometry((w.to_bits() as u64) ^ 0x57B0_0002);
        }
    }
    if (m.style.partial_start - 0.0).abs() > 1e-5 || (m.style.partial_end - 1.0).abs() > 1e-5 {
        m.style.partial_start = 0.0;
        m.style.partial_end = 1.0;
        m.mix_geometry(0x7A17_E0FF);
    }
    for c in &mut m.submobjects {
        restore_write_recursive(c, fills, strokes, widths, node_idx);
    }
}

impl Animation for Write {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        self.orig_fills.clear();
        self.orig_strokes.clear();
        self.orig_stroke_widths.clear();
        if let Some(m) = state.get_v_mut(self.target) {
            collect_write_orig(
                m,
                &mut self.orig_fills,
                &mut self.orig_strokes,
                &mut self.orig_stroke_widths,
            );
            m.visible = true;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(m) = state.get_v_mut(self.target) {
            m.visible = true;
            let total = count_leaves(m);
            let mut node_idx = 0;
            let mut leaf_idx = 0;
            apply_write_recursive(
                m,
                &self.orig_fills,
                &self.orig_strokes,
                &self.orig_stroke_widths,
                &mut node_idx,
                &mut leaf_idx,
                total,
                self.lag_ratio,
                alpha,
            );
        }
    }
    fn finish(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_v_mut(self.target) {
            m.visible = true;
            let mut node_idx = 0;
            restore_write_recursive(
                m,
                &self.orig_fills,
                &self.orig_strokes,
                &self.orig_stroke_widths,
                &mut node_idx,
            );
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

// ============================================================================
// FadeIn / FadeOut / GrowFromCenter / SpinInFromNothing
// ============================================================================

#[derive(Debug, Clone)]
pub struct FadeIn {
    pub target: MobjectId,
    pub duration: f64,
    pub rate_func: RateFunc,
    pub shift: DVec3,
    pub scale: f64,
    orig_fills: Vec<f32>,
    orig_strokes: Vec<f32>,
    base_transform: DMat4,
    center: DVec3,
}

impl FadeIn {
    pub fn new(target: VHandle) -> Self {
        Self {
            target: target.0,
            duration: 0.8,
            rate_func: RateFunc::Smooth,
            shift: DVec3::ZERO,
            scale: 1.0,
            orig_fills: Vec::new(),
            orig_strokes: Vec::new(),
            base_transform: DMat4::IDENTITY,
            center: DVec3::ZERO,
        }
    }
    pub fn with_shift(mut self, shift: DVec3) -> Self {
        self.shift = shift;
        self
    }
    pub fn with_scale(mut self, scale: f64) -> Self {
        self.scale = scale;
        self
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

fn apply_opacities_scaled(
    m: &mut VMobject,
    fills: &[f32],
    strokes: &[f32],
    cursor: &mut usize,
    factor: f32,
) {
    let idx = *cursor;
    *cursor += 1;
    m.style.fill_opacity = fills.get(idx).copied().unwrap_or(0.0) * factor;
    m.style.stroke_opacity = strokes.get(idx).copied().unwrap_or(1.0) * factor;
    for c in &mut m.submobjects {
        apply_opacities_scaled(c, fills, strokes, cursor, factor);
    }
}

impl Animation for FadeIn {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        self.orig_fills.clear();
        self.orig_strokes.clear();
        if let Some(m) = state.get_v_mut(self.target) {
            collect_opacities(m, &mut self.orig_fills, &mut self.orig_strokes);
            self.base_transform = m.transform;
            self.center = m.get_center();
            m.visible = true;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        let a = alpha.clamp(0.0, 1.0);
        if let Some(m) = state.get_v_mut(self.target) {
            m.visible = true;
            let mut cursor = 0;
            apply_opacities_scaled(m, &self.orig_fills, &self.orig_strokes, &mut cursor, a as f32);
            let cur_shift = -self.shift * (1.0 - a);
            let cur_scale = self.scale + (1.0 - self.scale) * a;
            m.transform = self.base_transform;
            if (cur_scale - 1.0).abs() > 1e-6 {
                m.scale_about(cur_scale, self.center);
            }
            if cur_shift.length_squared() > 1e-9 {
                m.shift(cur_shift);
            }
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct FadeOut {
    pub target: MobjectId,
    pub duration: f64,
    pub rate_func: RateFunc,
    pub shift: DVec3,
    pub scale: f64,
    orig_fills: Vec<f32>,
    orig_strokes: Vec<f32>,
    base_transform: DMat4,
    center: DVec3,
}

impl FadeOut {
    pub fn new(target: VHandle) -> Self {
        Self {
            target: target.0,
            duration: 0.8,
            rate_func: RateFunc::Smooth,
            shift: DVec3::ZERO,
            scale: 1.0,
            orig_fills: Vec::new(),
            orig_strokes: Vec::new(),
            base_transform: DMat4::IDENTITY,
            center: DVec3::ZERO,
        }
    }
    pub fn with_shift(mut self, shift: DVec3) -> Self {
        self.shift = shift;
        self
    }
    pub fn with_scale(mut self, scale: f64) -> Self {
        self.scale = scale;
        self
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for FadeOut {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        self.orig_fills.clear();
        self.orig_strokes.clear();
        if let Some(m) = state.get_v(self.target) {
            collect_opacities(m, &mut self.orig_fills, &mut self.orig_strokes);
            self.base_transform = m.transform;
            self.center = m.get_center();
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        let a = alpha.clamp(0.0, 1.0);
        if let Some(m) = state.get_v_mut(self.target) {
            let mut cursor = 0;
            apply_opacities_scaled(
                m,
                &self.orig_fills,
                &self.orig_strokes,
                &mut cursor,
                (1.0 - a) as f32,
            );
            let cur_shift = self.shift * a;
            let cur_scale = 1.0 + (self.scale - 1.0) * a;
            m.transform = self.base_transform;
            if (cur_scale - 1.0).abs() > 1e-6 {
                m.scale_about(cur_scale, self.center);
            }
            if cur_shift.length_squared() > 1e-9 {
                m.shift(cur_shift);
            }
        }
    }
    fn finish(&mut self, state: &mut SceneEvalState) {
        self.apply(state, 1.0);
        if let Some(m) = state.get_v_mut(self.target) {
            m.visible = false;
            m.transform = self.base_transform;
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct GrowFromCenter {
    pub target: MobjectId,
    pub duration: f64,
    pub rate_func: RateFunc,
    pub spin_angle: f64,
    base_transform: DMat4,
    center: DVec3,
}

impl GrowFromCenter {
    pub fn new(target: VHandle) -> Self {
        Self {
            target: target.0,
            duration: 0.9,
            rate_func: RateFunc::Smooth,
            spin_angle: 0.0,
            base_transform: DMat4::IDENTITY,
            center: DVec3::ZERO,
        }
    }
    pub fn spin_in(target: VHandle) -> Self {
        Self {
            spin_angle: std::f64::consts::PI,
            rate_func: RateFunc::EaseOutBack,
            ..Self::new(target)
        }
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for GrowFromCenter {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_v_mut(self.target) {
            self.base_transform = m.transform;
            self.center = m.get_center();
            m.visible = true;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        let s = alpha.clamp(0.001, 2.0);
        if let Some(m) = state.get_v_mut(self.target) {
            m.visible = true;
            m.transform = self.base_transform;
            m.scale_about(s, self.center);
            if self.spin_angle.abs() > 1e-6 {
                m.rotate_about(self.spin_angle * (1.0 - alpha), DVec3::Z, self.center);
            }
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

// ============================================================================
// Spatial Animations: Shift / MoveTo / Rotate / Scale / Indicate
// ============================================================================

#[derive(Debug, Clone)]
pub struct Shift {
    pub target: MobjectId,
    pub delta: DVec3,
    pub duration: f64,
    pub rate_func: RateFunc,
    base_transform: DMat4,
}

impl Shift {
    pub fn new(target: VHandle, delta: DVec3) -> Self {
        Self {
            target: target.0,
            delta,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            base_transform: DMat4::IDENTITY,
        }
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for Shift {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_v(self.target) {
            self.base_transform = m.transform;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(m) = state.get_v_mut(self.target) {
            m.transform = DMat4::from_translation(self.delta * alpha) * self.base_transform;
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct MoveTo {
    pub target: MobjectId,
    pub destination: DVec3,
    pub duration: f64,
    pub rate_func: RateFunc,
    base_transform: DMat4,
    delta: DVec3,
}

impl MoveTo {
    pub fn new(target: VHandle, destination: DVec3) -> Self {
        Self {
            target: target.0,
            destination,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            base_transform: DMat4::IDENTITY,
            delta: DVec3::ZERO,
        }
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for MoveTo {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_v(self.target) {
            self.base_transform = m.transform;
            self.delta = self.destination - m.get_center();
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(m) = state.get_v_mut(self.target) {
            m.transform = DMat4::from_translation(self.delta * alpha) * self.base_transform;
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct Rotate {
    pub target: MobjectId,
    pub angle: f64,
    pub axis: DVec3,
    pub about_point: Option<DVec3>,
    pub duration: f64,
    pub rate_func: RateFunc,
    base_transform: DMat4,
    resolved_pivot: DVec3,
}

impl Rotate {
    pub fn new(target: VHandle, angle: f64) -> Self {
        Self {
            target: target.0,
            angle,
            axis: DVec3::Z,
            about_point: None,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            base_transform: DMat4::IDENTITY,
            resolved_pivot: DVec3::ZERO,
        }
    }
    pub fn with_axis(mut self, axis: DVec3) -> Self {
        self.axis = axis;
        self
    }
    pub fn about(mut self, pt: DVec3) -> Self {
        self.about_point = Some(pt);
        self
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for Rotate {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_v(self.target) {
            self.base_transform = m.transform;
            self.resolved_pivot = self.about_point.unwrap_or_else(|| m.get_center());
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(m) = state.get_v_mut(self.target) {
            m.transform = self.base_transform;
            m.rotate_about(self.angle * alpha, self.axis, self.resolved_pivot);
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct Scale {
    pub target: MobjectId,
    pub factor: f64,
    pub about_point: Option<DVec3>,
    pub duration: f64,
    pub rate_func: RateFunc,
    base_transform: DMat4,
    resolved_pivot: DVec3,
}

impl Scale {
    pub fn new(target: VHandle, factor: f64) -> Self {
        Self {
            target: target.0,
            factor,
            about_point: None,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            base_transform: DMat4::IDENTITY,
            resolved_pivot: DVec3::ZERO,
        }
    }
    pub fn about(mut self, pt: DVec3) -> Self {
        self.about_point = Some(pt);
        self
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for Scale {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_v(self.target) {
            self.base_transform = m.transform;
            self.resolved_pivot = self.about_point.unwrap_or_else(|| m.get_center());
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(m) = state.get_v_mut(self.target) {
            let s = 1.0 + (self.factor - 1.0) * alpha;
            m.transform = self.base_transform;
            m.scale_about(s, self.resolved_pivot);
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct Indicate {
    pub target: MobjectId,
    pub scale_factor: f64,
    pub highlight_color: Color,
    pub duration: f64,
    pub rate_func: RateFunc,
    base_transform: DMat4,
    center: DVec3,
    orig_fill_colors: Vec<Color>,
    orig_stroke_colors: Vec<Color>,
}

impl Indicate {
    pub fn new(target: VHandle) -> Self {
        Self {
            target: target.0,
            scale_factor: 1.2,
            highlight_color: YELLOW,
            duration: 0.75,
            rate_func: RateFunc::ThereAndBack,
            base_transform: DMat4::IDENTITY,
            center: DVec3::ZERO,
            orig_fill_colors: Vec::new(),
            orig_stroke_colors: Vec::new(),
        }
    }
    pub fn with_color(mut self, c: Color) -> Self {
        self.highlight_color = c;
        self
    }
    pub fn with_scale(mut self, s: f64) -> Self {
        self.scale_factor = s;
        self
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
}

fn collect_colors(m: &VMobject, fills: &mut Vec<Color>, strokes: &mut Vec<Color>) {
    fills.push(m.style.fill_color);
    strokes.push(m.style.stroke_color);
    for c in &m.submobjects {
        collect_colors(c, fills, strokes);
    }
}

fn lerp_colors(
    m: &mut VMobject,
    fills: &[Color],
    strokes: &[Color],
    cursor: &mut usize,
    highlight: Color,
    t: f32,
) {
    let idx = *cursor;
    *cursor += 1;
    let f = fills.get(idx).copied().unwrap_or(highlight);
    let s = strokes.get(idx).copied().unwrap_or(highlight);
    m.style.fill_color = f.lerp(highlight, t);
    m.style.stroke_color = s.lerp(highlight, t);
    for c in &mut m.submobjects {
        lerp_colors(c, fills, strokes, cursor, highlight, t);
    }
}

impl Animation for Indicate {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        self.orig_fill_colors.clear();
        self.orig_stroke_colors.clear();
        if let Some(m) = state.get_v(self.target) {
            self.base_transform = m.transform;
            self.center = m.get_center();
            collect_colors(m, &mut self.orig_fill_colors, &mut self.orig_stroke_colors);
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(m) = state.get_v_mut(self.target) {
            let s = 1.0 + (self.scale_factor - 1.0) * alpha;
            m.transform = self.base_transform;
            m.scale_about(s, self.center);
            let mut cursor = 0;
            lerp_colors(
                m,
                &self.orig_fill_colors,
                &self.orig_stroke_colors,
                &mut cursor,
                self.highlight_color,
                alpha as f32,
            );
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

/// Draws a temporary highlight rectangle around a mobject and fades it away.
#[derive(Debug, Clone)]
pub struct Circumscribe {
    pub target: MobjectId,
    pub color: Color,
    pub buff: f64,
    pub duration: f64,
    pub rate_func: RateFunc,
    ephemeral_id: Option<MobjectId>,
}

impl Circumscribe {
    pub fn new(target: VHandle) -> Self {
        Self {
            target: target.0,
            color: YELLOW,
            buff: 0.15,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            ephemeral_id: None,
        }
    }
    pub fn with_color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
}

impl Animation for Circumscribe {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_v(self.target) {
            let bb = m.bounding_box();
            let rect = Rectangle::new(bb.width() + self.buff * 2.0, bb.height() + self.buff * 2.0)
                .with_stroke(self.color, 4.5, 1.0)
                .moved_to(bb.center());
            self.ephemeral_id = Some(state.push_ephemeral_v(rect));
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(id) = self.ephemeral_id {
            if let Some(r) = state.get_v_mut(id) {
                let a = alpha.clamp(0.0, 1.0) as f32;
                let (s, e) = if a < 0.5 {
                    (0.0, a * 2.0)
                } else {
                    ((a - 0.5) * 2.0, 1.0)
                };
                r.set_partial(s, e);
                r.mix_geometry((a.to_bits() as u64) ^ 0xC1BC_0001);
                r.visible = a > 0.001 && a < 0.999;
            }
        }
    }
    fn finish(&mut self, state: &mut SceneEvalState) {
        if let Some(id) = self.ephemeral_id {
            if let Some(r) = state.get_v_mut(id) {
                r.visible = false;
            }
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

/// Radiates burst lines outward from a point or target mobject center.
#[derive(Debug, Clone)]
pub struct Flash {
    pub point: DVec3,
    pub target_id: Option<MobjectId>,
    pub color: Color,
    pub num_lines: usize,
    pub flash_radius: f64,
    pub line_length: f64,
    pub duration: f64,
    ephemeral_id: Option<MobjectId>,
}

impl Flash {
    pub fn at(point: DVec3) -> Self {
        Self {
            point,
            target_id: None,
            color: YELLOW,
            num_lines: 12,
            flash_radius: 0.25,
            line_length: 0.25,
            duration: 0.7,
            ephemeral_id: None,
        }
    }
    pub fn on(target: VHandle) -> Self {
        Self {
            target_id: Some(target.0),
            ..Self::at(DVec3::ZERO)
        }
    }
    pub fn with_color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
}

impl Animation for Flash {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        RateFunc::Linear
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        let center = self
            .target_id
            .and_then(|id| state.get_v(id))
            .map(|m| m.get_center())
            .unwrap_or(self.point);
        let mut lines = Vec::with_capacity(self.num_lines);
        for i in 0..self.num_lines {
            let a = std::f64::consts::TAU * i as f64 / self.num_lines as f64;
            let dir = DVec3::new(a.cos(), a.sin(), 0.0);
            let p0 = center + dir * self.flash_radius;
            let p1 = center + dir * (self.flash_radius + self.line_length);
            lines.push(Line::new(p0, p1).with_stroke(self.color, 3.5, 1.0));
        }
        self.ephemeral_id = Some(state.push_ephemeral_v(VMobject::group(lines)));
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(id) = self.ephemeral_id {
            if let Some(g) = state.get_v_mut(id) {
                let a = alpha.clamp(0.0, 1.0) as f32;
                let (s, e) = if a < 0.5 {
                    (0.0, a * 2.0)
                } else {
                    ((a - 0.5) * 2.0, 1.0)
                };
                g.set_partial(s, e);
                g.mix_geometry((a.to_bits() as u64) ^ 0xF1A5_0001);
                g.visible = a > 0.001 && a < 0.999;
            }
        }
    }
    fn finish(&mut self, state: &mut SceneEvalState) {
        if let Some(id) = self.ephemeral_id {
            if let Some(g) = state.get_v_mut(id) {
                g.visible = false;
            }
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

// ============================================================================
// Transform / ReplacementTransform (Bezier path morphing!)
// ============================================================================

#[derive(Debug, Clone)]
pub struct Transform {
    pub source: MobjectId,
    pub target_template: VMobject,
    pub replace_on_finish: bool,
    pub hide_target_id: Option<MobjectId>,
    pub duration: f64,
    pub rate_func: RateFunc,
    aligned_start: BezierPath,
    aligned_end: BezierPath,
    start_style: rusthim_core::MobjectStyle,
    end_style: rusthim_core::MobjectStyle,
}

impl Transform {
    pub fn new(source: VHandle, target: VMobject) -> Self {
        Self {
            source: source.0,
            target_template: target,
            replace_on_finish: false,
            hide_target_id: None,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            aligned_start: BezierPath::new(),
            aligned_end: BezierPath::new(),
            start_style: Default::default(),
            end_style: Default::default(),
        }
    }

    /// Morphs `source` into the object referred to by `target_handle`, hiding `source` on finish
    /// and showing `target_handle`.
    pub fn replacement(source: VHandle, target: VHandle) -> Self {
        Self {
            source: source.0,
            target_template: VMobject::new(),
            replace_on_finish: true,
            hide_target_id: Some(target.0),
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            aligned_start: BezierPath::new(),
            aligned_end: BezierPath::new(),
            start_style: Default::default(),
            end_style: Default::default(),
        }
    }

    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }

    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

fn representative_style(m: &VMobject) -> rusthim_core::MobjectStyle {
    if !m.path.is_empty() || m.submobjects.is_empty() {
        m.style
    } else {
        representative_style(&m.submobjects[0])
    }
}

impl Animation for Transform {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(tid) = self.hide_target_id {
            if let Some(t) = state.get_v(tid).cloned() {
                self.target_template = t;
            }
        }
        let start_path = state
            .get_v(self.source)
            .map(|s| s.to_flat_world_path())
            .unwrap_or_default();
        self.start_style = state
            .get_v(self.source)
            .map(representative_style)
            .unwrap_or_default();
        let end_path = self.target_template.to_flat_world_path();
        self.end_style = representative_style(&self.target_template);

        let (a, b) = BezierPath::align_for_morph(&start_path, &end_path);
        self.aligned_start = a;
        self.aligned_end = b;
        if let Some(s) = state.get_v_mut(self.source) {
            s.visible = true;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(s) = state.get_v_mut(self.source) {
            s.visible = true;
            s.submobjects.clear();
            s.transform = DMat4::IDENTITY;
            s.path = self.aligned_start.lerp(&self.aligned_end, alpha);
            s.style = self.start_style.lerp(&self.end_style, alpha as f32);
            s.mix_full_geometry(alpha.to_bits() ^ 0x7BA5_F001);
        }
    }
    fn finish(&mut self, state: &mut SceneEvalState) {
        if self.replace_on_finish {
            if let Some(s) = state.get_v_mut(self.source) {
                s.visible = false;
            }
            if let Some(tid) = self.hide_target_id {
                if let Some(t) = state.get_v_mut(tid) {
                    t.visible = true;
                }
            }
        } else {
            let mut final_mob = self.target_template.clone();
            final_mob.id = self.source;
            final_mob.visible = true;
            final_mob.bump_geometry();
            if let Some(s) = state.get_v_mut(self.source) {
                *s = final_mob;
            }
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

// ============================================================================
// ValueTracker Animation
// ============================================================================

#[derive(Debug, Clone)]
pub struct AnimateValue {
    pub tracker: ValueTracker,
    pub target_value: f64,
    pub start_value: f64,
    pub duration: f64,
    pub rate_func: RateFunc,
}

impl AnimateValue {
    pub fn new(tracker: ValueTracker, target_value: f64) -> Self {
        Self {
            start_value: tracker.get(),
            tracker,
            target_value,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
        }
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for AnimateValue {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, _state: &mut SceneEvalState) {
        self.start_value = self.tracker.get();
    }
    fn apply(&mut self, _state: &mut SceneEvalState, alpha: f64) {
        let v = self.start_value + (self.target_value - self.start_value) * alpha;
        self.tracker.set(v);
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

// ============================================================================
// Combinators: AnimationGroup / LaggedStart / Succession
// ============================================================================

#[derive(Clone)]
pub struct AnimationGroup {
    anims: Vec<Box<dyn Animation>>,
    lag_ratio: f64,
    total_duration: f64,
    started: Vec<bool>,
    finished: Vec<bool>,
    starts: Vec<f64>,
}

impl AnimationGroup {
    pub fn new(anims: Vec<Box<dyn Animation>>) -> Self {
        Self::with_lag_ratio(anims, 0.0)
    }

    pub fn lagged(anims: Vec<Box<dyn Animation>>, lag_ratio: f64) -> Self {
        Self::with_lag_ratio(anims, lag_ratio)
    }

    pub fn succession(anims: Vec<Box<dyn Animation>>) -> Self {
        Self::with_lag_ratio(anims, 1.0)
    }

    fn with_lag_ratio(anims: Vec<Box<dyn Animation>>, lag_ratio: f64) -> Self {
        let lag = lag_ratio.max(0.0);
        let mut starts = Vec::with_capacity(anims.len());
        let mut cur_start = 0.0;
        let mut max_end = 0.0_f64;
        for a in &anims {
            starts.push(cur_start);
            let d = a.duration();
            max_end = max_end.max(cur_start + d);
            cur_start += lag * d;
        }
        let n = anims.len();
        Self {
            anims,
            lag_ratio: lag,
            total_duration: max_end.max(1e-4),
            started: vec![false; n],
            finished: vec![false; n],
            starts,
        }
    }
}

impl Animation for AnimationGroup {
    fn duration(&self) -> f64 {
        self.total_duration
    }
    fn rate_func(&self) -> RateFunc {
        RateFunc::Linear
    }
    fn setup(&mut self, _state: &mut SceneEvalState) {
        self.started.fill(false);
        self.finished.fill(false);
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        let t = alpha * self.total_duration;
        for i in 0..self.anims.len() {
            let s = self.starts[i];
            let d = self.anims[i].duration();
            if t < s {
                continue;
            }
            if !self.started[i] {
                self.anims[i].setup(state);
                self.started[i] = true;
            }
            if t >= s + d {
                if !self.finished[i] {
                    self.anims[i].finish(state);
                    self.finished[i] = true;
                } else {
                    self.anims[i].finish(state);
                }
            } else {
                let raw = ((t - s) / d).clamp(0.0, 1.0);
                let eased = self.anims[i].rate_func().eval(raw);
                self.anims[i].apply(state, eased);
            }
        }
    }
    fn finish(&mut self, state: &mut SceneEvalState) {
        for i in 0..self.anims.len() {
            if !self.started[i] {
                self.anims[i].setup(state);
                self.started[i] = true;
            }
            self.anims[i].finish(state);
            self.finished[i] = true;
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(Self {
            anims: self.anims.clone(),
            lag_ratio: self.lag_ratio,
            total_duration: self.total_duration,
            started: self.started.clone(),
            finished: self.finished.clone(),
            starts: self.starts.clone(),
        })
    }
}

// ============================================================================
// 3D Mesh & Camera Animations
// ============================================================================

#[derive(Debug, Clone)]
pub struct MeshFadeIn {
    pub target: MobjectId,
    pub duration: f64,
    pub rate_func: RateFunc,
    target_opacity: f32,
}

impl MeshFadeIn {
    pub fn new(target: MHandle) -> Self {
        Self {
            target: target.0,
            duration: 1.0,
            rate_func: RateFunc::Smooth,
            target_opacity: 1.0,
        }
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
}

impl Animation for MeshFadeIn {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_m_mut(self.target) {
            self.target_opacity = m.material.opacity;
            m.visible = true;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(m) = state.get_m_mut(self.target) {
            m.visible = true;
            m.material.opacity = self.target_opacity * alpha as f32;
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

/// Morphs a `Mesh3D` smoothly into a target `Mesh3D` with matching vertex topology.
#[derive(Debug, Clone)]
pub struct MeshTransform {
    pub source: MobjectId,
    pub target_mesh: Mesh3D,
    pub duration: f64,
    pub rate_func: RateFunc,
    start_verts: Vec<Vertex3D>,
    end_verts: Vec<Vertex3D>,
}

impl MeshTransform {
    pub fn new(source: MHandle, target: Mesh3D) -> Self {
        Self {
            source: source.0,
            target_mesh: target,
            duration: 1.5,
            rate_func: RateFunc::Smooth,
            start_verts: Vec::new(),
            end_verts: Vec::new(),
        }
    }

    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }

    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for MeshTransform {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_m_mut(self.source) {
            self.start_verts = m.vertices().to_vec();
            self.end_verts = self.target_mesh.vertices().to_vec();
            m.visible = true;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        let a = alpha.clamp(0.0, 1.0) as f32;
        if let Some(m) = state.get_m_mut(self.source) {
            m.visible = true;
            let count = self.start_verts.len().min(self.end_verts.len());
            let new_verts: Vec<Vertex3D> = (0..count)
                .into_par_iter()
                .map(|i| {
                    let s = &self.start_verts[i];
                    let e = &self.end_verts[i];
                    let nx = s.normal[0] + (e.normal[0] - s.normal[0]) * a;
                    let ny = s.normal[1] + (e.normal[1] - s.normal[1]) * a;
                    let nz = s.normal[2] + (e.normal[2] - s.normal[2]) * a;
                    let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
                    Vertex3D {
                        position: [
                            s.position[0] + (e.position[0] - s.position[0]) * a,
                            s.position[1] + (e.position[1] - s.position[1]) * a,
                            s.position[2] + (e.position[2] - s.position[2]) * a,
                        ],
                        normal: [nx / nlen, ny / nlen, nz / nlen],
                        color: [
                            s.color[0] + (e.color[0] - s.color[0]) * a,
                            s.color[1] + (e.color[1] - s.color[1]) * a,
                            s.color[2] + (e.color[2] - s.color[2]) * a,
                            s.color[3] + (e.color[3] - s.color[3]) * a,
                        ],
                    }
                })
                .collect();
            m.geometry = Arc::new(MeshGeometry {
                vertices: new_verts,
                indices: m.geometry.indices.clone(),
                wire_indices: m.geometry.wire_indices.clone(),
            });
            let mut z = m.geometry_version.wrapping_add(alpha.to_bits() ^ 0x3D7A_1101);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            m.geometry_version = z ^ (z >> 31);
        }
    }
    fn finish(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_m_mut(self.source) {
            m.visible = true;
            m.geometry = self.target_mesh.geometry.clone();
            let mut z = m.geometry_version.wrapping_add(0x3D7A_FFFF);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            m.geometry_version = z ^ (z >> 31);
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct MeshRotate {
    pub target: MobjectId,
    pub angle: f64,
    pub axis: DVec3,
    pub duration: f64,
    pub rate_func: RateFunc,
    base_transform: DMat4,
}

impl MeshRotate {
    pub fn new(target: MHandle, angle: f64, axis: DVec3) -> Self {
        Self {
            target: target.0,
            angle,
            axis: axis.normalize_or(DVec3::Z),
            duration: 2.0,
            rate_func: RateFunc::Smooth,
            base_transform: DMat4::IDENTITY,
        }
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Animation for MeshRotate {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        if let Some(m) = state.get_m(self.target) {
            self.base_transform = m.transform;
        }
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        if let Some(m) = state.get_m_mut(self.target) {
            m.transform = DMat4::from_axis_angle(self.axis, self.angle * alpha) * self.base_transform;
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct CameraMove {
    pub phi: Option<f64>,
    pub theta: Option<f64>,
    pub gamma: Option<f64>,
    pub frame_center: Option<DVec3>,
    pub frame_height: Option<f64>,
    pub duration: f64,
    pub rate_func: RateFunc,
    start_cam: Camera,
}

impl CameraMove {
    pub fn new() -> Self {
        Self {
            phi: None,
            theta: None,
            gamma: None,
            frame_center: None,
            frame_height: None,
            duration: 1.5,
            rate_func: RateFunc::Smooth,
            start_cam: Camera::default(),
        }
    }
    pub fn phi(mut self, v: f64) -> Self {
        self.phi = Some(v);
        self
    }
    pub fn theta(mut self, v: f64) -> Self {
        self.theta = Some(v);
        self
    }
    pub fn gamma(mut self, v: f64) -> Self {
        self.gamma = Some(v);
        self
    }
    pub fn center(mut self, c: DVec3) -> Self {
        self.frame_center = Some(c);
        self
    }
    pub fn frame_height(mut self, h: f64) -> Self {
        self.frame_height = Some(h);
        self
    }
    pub fn with_duration(mut self, d: f64) -> Self {
        self.duration = d.max(1e-4);
        self
    }
    pub fn with_rate_func(mut self, rf: RateFunc) -> Self {
        self.rate_func = rf;
        self
    }
}

impl Default for CameraMove {
    fn default() -> Self {
        Self::new()
    }
}

impl Animation for CameraMove {
    fn duration(&self) -> f64 {
        self.duration
    }
    fn rate_func(&self) -> RateFunc {
        self.rate_func
    }
    fn setup(&mut self, state: &mut SceneEvalState) {
        self.start_cam = state.camera.clone();
    }
    fn apply(&mut self, state: &mut SceneEvalState, alpha: f64) {
        let a = alpha.clamp(0.0, 1.0);
        if let Some(p) = self.phi {
            state.camera.phi = self.start_cam.phi + (p - self.start_cam.phi) * a;
            if state.camera.phi.abs() > 1e-4 {
                state.camera.orthographic = false;
            }
        }
        if let Some(t) = self.theta {
            state.camera.theta = self.start_cam.theta + (t - self.start_cam.theta) * a;
        }
        if let Some(g) = self.gamma {
            state.camera.gamma = self.start_cam.gamma + (g - self.start_cam.gamma) * a;
        }
        if let Some(c) = self.frame_center {
            state.camera.frame_center = self.start_cam.frame_center.lerp(c, a);
        }
        if let Some(h) = self.frame_height {
            state.camera.frame_height =
                self.start_cam.frame_height + (h - self.start_cam.frame_height) * a;
        }
    }
    fn clone_box(&self) -> Box<dyn Animation> {
        Box::new(self.clone())
    }
}

// ============================================================================
// Scene & Timeline (Random-access scrubbing + Updaters + Ambient Camera)
// ============================================================================

#[derive(Clone)]
struct Segment {
    start_time: f64,
    duration: f64,
    anims: Vec<Box<dyn Animation>>,
}

impl Segment {
    fn end_time(&self) -> f64 {
        self.start_time + self.duration
    }
}

#[derive(Clone)]
struct AmbientCamSpan {
    start_time: f64,
    end_time: Option<f64>,
    theta_rate: f64,
    phi_rate: f64,
}

type VUpdaterFn = Arc<dyn Fn(&mut VMobject, f64) + Send + Sync>;
type AlwaysRedrawVFn = Arc<dyn Fn(f64) -> VMobject + Send + Sync>;

#[derive(Clone)]
struct VUpdaterEntry {
    target: MobjectId,
    start_time: f64,
    end_time: Option<f64>,
    func: VUpdaterFn,
}

#[derive(Clone)]
struct AlwaysRedrawEntry {
    target: MobjectId,
    start_time: f64,
    end_time: Option<f64>,
    func: AlwaysRedrawVFn,
}

#[derive(Clone)]
struct TrackerReset {
    tracker: ValueTracker,
    initial_value: f64,
}

/// Complete Manim-style scene holding mobjects, 3D meshes, camera, timeline segments, and updaters.
#[derive(Clone)]
pub struct Scene {
    pub name: String,
    initial_vobjects: Vec<VMobject>,
    initial_meshes: Vec<Mesh3D>,
    initial_v_index: HashMap<MobjectId, usize>,
    initial_m_index: HashMap<MobjectId, usize>,
    pub camera: Camera,
    segments: Vec<Segment>,
    v_updaters: Vec<VUpdaterEntry>,
    always_redraws: Vec<AlwaysRedrawEntry>,
    ambient_cam: Vec<AmbientCamSpan>,
    trackers: Vec<TrackerReset>,
    cursor_time: f64,
}

impl Scene {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            initial_vobjects: Vec::new(),
            initial_meshes: Vec::new(),
            initial_v_index: HashMap::new(),
            initial_m_index: HashMap::new(),
            camera: Camera::default(),
            segments: Vec::new(),
            v_updaters: Vec::new(),
            always_redraws: Vec::new(),
            ambient_cam: Vec::new(),
            trackers: Vec::new(),
            cursor_time: 0.0,
        }
    }

    pub fn set_background(&mut self, color: Color) {
        self.camera.background_color = color;
    }

    pub fn set_camera_orientation(&mut self, phi: f64, theta: f64, gamma: f64) {
        self.camera.phi = phi;
        self.camera.theta = theta;
        self.camera.gamma = gamma;
        self.camera.orthographic = phi.abs() <= 1e-4;
    }

    pub fn total_duration(&self) -> f64 {
        self.cursor_time.max(0.001)
    }

    /// Returns the end timestamp (in seconds) of each played segment for storyboard inspection.
    pub fn segment_end_times(&self) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.segments.len());
        for s in &self.segments {
            if !s.anims.is_empty() || s.duration > 0.0 {
                out.push(s.end_time());
            }
        }
        if out.is_empty() {
            out.push(0.0);
        }
        out
    }

    /// Registers a `ValueTracker` so timeline scrubbing resets it deterministically before evaluation.
    pub fn register_tracker(&mut self, initial: f64) -> ValueTracker {
        let vt = ValueTracker::new(initial);
        self.trackers.push(TrackerReset {
            tracker: vt.clone(),
            initial_value: initial,
        });
        vt
    }

    /// Adds a visible `VMobject` to the scene and returns its `VHandle`.
    pub fn add(&mut self, mut mob: VMobject) -> VHandle {
        mob.visible = true;
        self.register_v(mob)
    }

    /// Registers a `VMobject` as initially hidden (e.g. before `Create` / `FadeIn` / `Write`).
    pub fn prepare(&mut self, mut mob: VMobject) -> VHandle {
        mob.visible = false;
        self.register_v(mob)
    }

    fn register_v(&mut self, mob: VMobject) -> VHandle {
        let id = mob.id;
        if let Some(&idx) = self.initial_v_index.get(&id) {
            self.initial_vobjects[idx] = mob;
        } else {
            let idx = self.initial_vobjects.len();
            self.initial_vobjects.push(mob);
            self.initial_v_index.insert(id, idx);
        }
        VHandle(id)
    }

    pub fn add_mesh(&mut self, mut mesh: Mesh3D) -> MHandle {
        mesh.visible = true;
        self.register_m(mesh)
    }

    pub fn prepare_mesh(&mut self, mut mesh: Mesh3D) -> MHandle {
        mesh.visible = false;
        self.register_m(mesh)
    }

    fn register_m(&mut self, mesh: Mesh3D) -> MHandle {
        let id = mesh.id;
        if let Some(&idx) = self.initial_m_index.get(&id) {
            self.initial_meshes[idx] = mesh;
        } else {
            let idx = self.initial_meshes.len();
            self.initial_meshes.push(mesh);
            self.initial_m_index.insert(id, idx);
        }
        MHandle(id)
    }

    /// Plays one or more animations simultaneously, advancing the scene clock.
    pub fn play<A: Animation + 'static>(&mut self, anim: A) {
        self.play_all(vec![Box::new(anim)]);
    }

    pub fn play_all(&mut self, anims: Vec<Box<dyn Animation>>) {
        let duration = anims
            .iter()
            .map(|a| a.duration())
            .fold(0.0_f64, f64::max)
            .max(1e-4);
        let seg = Segment {
            start_time: self.cursor_time,
            duration,
            anims,
        };
        self.cursor_time += duration;
        self.segments.push(seg);
    }

    pub fn wait(&mut self, duration: f64) {
        let d = duration.max(0.0);
        self.segments.push(Segment {
            start_time: self.cursor_time,
            duration: d,
            anims: Vec::new(),
        });
        self.cursor_time += d;
    }

    pub fn add_updater<F>(&mut self, target: VHandle, func: F)
    where
        F: Fn(&mut VMobject, f64) + Send + Sync + 'static,
    {
        self.v_updaters.push(VUpdaterEntry {
            target: target.0,
            start_time: self.cursor_time,
            end_time: None,
            func: Arc::new(func),
        });
    }

    /// Registers a `VMobject` that is rebuilt from scratch every frame using closure `func(t)`.
    pub fn always_redraw<F>(&mut self, func: F) -> VHandle
    where
        F: Fn(f64) -> VMobject + Send + Sync + 'static,
    {
        let initial = func(self.cursor_time);
        let handle = self.add(initial);
        self.always_redraws.push(AlwaysRedrawEntry {
            target: handle.0,
            start_time: 0.0,
            end_time: None,
            func: Arc::new(func),
        });
        handle
    }

    pub fn begin_ambient_camera_rotation(&mut self, theta_rate: f64, phi_rate: f64) {
        self.ambient_cam.push(AmbientCamSpan {
            start_time: self.cursor_time,
            end_time: None,
            theta_rate,
            phi_rate,
        });
    }

    pub fn stop_ambient_camera_rotation(&mut self) {
        if let Some(last) = self.ambient_cam.last_mut() {
            if last.end_time.is_none() {
                last.end_time = Some(self.cursor_time);
            }
        }
    }

    /// Evaluates the exact scene state at any timestamp `t` (supports forward/backward scrubbing!).
    pub fn evaluate_at(&self, t: f64) -> SceneEvalState {
        let t = t.clamp(0.0, self.total_duration());
        for tr in &self.trackers {
            tr.tracker.set(tr.initial_value);
        }

        let mut state = SceneEvalState {
            vobjects: self.initial_vobjects.clone(),
            meshes: self.initial_meshes.clone(),
            camera: self.camera.clone(),
            v_index: self.initial_v_index.clone(),
            m_index: self.initial_m_index.clone(),
        };

        for seg in &self.segments {
            if t < seg.start_time {
                break;
            }
            if seg.anims.is_empty() {
                continue;
            }
            let mut anims = seg.anims.clone();
            for anim in &mut anims {
                anim.setup(&mut state);
                let anim_end = seg.start_time + anim.duration();
                if t >= anim_end || t >= seg.end_time() {
                    anim.finish(&mut state);
                } else {
                    let raw = ((t - seg.start_time) / anim.duration()).clamp(0.0, 1.0);
                    let eased = anim.rate_func().eval(raw);
                    anim.apply(&mut state, eased);
                }
            }
        }

        // Ambient camera rotations
        for span in &self.ambient_cam {
            if t > span.start_time {
                let end = span.end_time.unwrap_or(f64::INFINITY).min(t);
                let dt = (end - span.start_time).max(0.0);
                state.camera.orbit(span.theta_rate * dt, span.phi_rate * dt);
            }
        }

        // Always-redraw objects (preserving the handle's ID so animations/render caches stay linked)
        for ar in &self.always_redraws {
            let active = t >= ar.start_time && ar.end_time.map(|e| t <= e).unwrap_or(true);
            if active {
                let mut rebuilt = (ar.func)(t);
                rebuilt.id = ar.target;
                rebuilt.visible = true;
                if let Some(slot) = state.get_v_mut(ar.target) {
                    let prev_ver = slot.geometry_version;
                    *slot = rebuilt;
                    slot.geometry_version = prev_ver;
                    slot.mix_full_geometry(t.to_bits() ^ 0xA1FA_7ED0);
                }
            }
        }

        // Per-object updaters
        for up in &self.v_updaters {
            let active = t >= up.start_time && up.end_time.map(|e| t <= e).unwrap_or(true);
            if active {
                if let Some(m) = state.get_v_mut(up.target) {
                    (up.func)(m, t);
                }
            }
        }

        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusthim_core::{Circle, RIGHT, Square};

    #[test]
    fn random_access_scrubbing_is_deterministic() {
        let mut scene = Scene::new("test");
        let c = scene.prepare(Circle::new(1.0));
        scene.play(Create::new(c).with_duration(1.0));
        scene.play(Shift::new(c, RIGHT * 2.0).with_duration(1.0));

        let s_mid = scene.evaluate_at(1.5);
        let s_end = scene.evaluate_at(2.0);
        let s_scrub_back = scene.evaluate_at(1.5);

        let x_mid = s_mid.get_v(c.0).unwrap().get_center().x;
        let x_end = s_end.get_v(c.0).unwrap().get_center().x;
        let x_back = s_scrub_back.get_v(c.0).unwrap().get_center().x;

        assert!((x_mid - 1.0).abs() < 1e-6);
        assert!((x_end - 2.0).abs() < 1e-6);
        assert!((x_mid - x_back).abs() < 1e-9);
    }

    #[test]
    fn transform_and_value_tracker_work() {
        let mut scene = Scene::new("vt");
        let vt = scene.register_tracker(0.0);
        let sq = scene.add(Square::new(1.0));
        scene.add_updater(sq, {
            let vt = vt.clone();
            move |m, _| {
                let x = vt.get();
                m.move_to(DVec3::new(x, 0.0, 0.0));
            }
        });
        scene.play(AnimateValue::new(vt.clone(), 4.0).with_duration(1.0));
        let s = scene.evaluate_at(0.5);
        assert!((s.get_v(sq.0).unwrap().get_center().x - 2.0).abs() < 1e-6);
        let s0 = scene.evaluate_at(0.0);
        assert!(s0.get_v(sq.0).unwrap().get_center().x.abs() < 1e-6);
    }

    #[test]
    fn transform_geometry_version_updates_per_alpha_and_stabilizes_on_finish() {
        let mut scene = Scene::new("morph");
        let c = scene.add(Circle::new(1.0));
        scene.play(Transform::new(c, Square::new(2.0)).with_duration(1.0));
        scene.wait(1.0);

        let a = scene.evaluate_at(0.3).get_v(c.0).unwrap().geometry_version;
        let b = scene.evaluate_at(0.7).get_v(c.0).unwrap().geometry_version;
        let f1 = scene.evaluate_at(1.2).get_v(c.0).unwrap().geometry_version;
        let f2 = scene.evaluate_at(1.8).get_v(c.0).unwrap().geometry_version;

        assert_ne!(a, b);
        assert_eq!(f1, f2);
    }

    #[test]
    fn indicate_returns_to_original_state_on_finish() {
        let mut scene = Scene::new("indicate");
        let sq = scene.add(Square::new(2.0).with_color(rusthim_core::TEAL_A));
        scene.play(Indicate::new(sq).with_duration(1.0));
        scene.wait(0.5);

        let mid = scene.evaluate_at(0.5);
        assert!(mid.get_v(sq.0).unwrap().get_width() > 2.2);

        let end = scene.evaluate_at(1.2);
        let mob = end.get_v(sq.0).unwrap();
        assert!((mob.get_width() - 2.0).abs() < 1e-4);
        assert!((mob.style.stroke_color.g - rusthim_core::TEAL_A.g).abs() < 1e-4);
    }
}
