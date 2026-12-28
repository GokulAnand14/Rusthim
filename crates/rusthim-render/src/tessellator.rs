//! Parallel CPU-to-GPU Bezier tessellation using `lyon_tessellation` + `rayon`.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, LineCap, LineJoin,
    StrokeOptions, StrokeTessellator, StrokeVertex, VertexBuffers,
};
use rusthim_core::{BezierPath, CubicBezier, VMobject};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct VectorVertex {
    pub pos: [f32; 3],
}

#[derive(Debug, Clone, Default)]
pub struct TessellatedFill {
    pub vertices: Vec<VectorVertex>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct TessellatedStroke {
    pub vertices: Vec<VectorVertex>,
    pub indices: Vec<u32>,
}

fn is_planar_xy(path: &BezierPath) -> bool {
    const EPS: f64 = 1e-4;
    for sp in &path.subpaths {
        for s in &sp.segments {
            if s.p0.z.abs() > EPS || s.p1.z.abs() > EPS || s.p2.z.abs() > EPS || s.p3.z.abs() > EPS
            {
                return false;
            }
        }
    }
    true
}

fn build_lyon_path(path: &BezierPath) -> Path {
    let mut builder = Path::builder();
    for sp in &path.subpaths {
        if sp.segments.is_empty() {
            continue;
        }
        let first = sp.segments[0].p0;
        builder.begin(point(first.x as f32, first.y as f32));
        for seg in &sp.segments {
            builder.cubic_bezier_to(
                point(seg.p1.x as f32, seg.p1.y as f32),
                point(seg.p2.x as f32, seg.p2.y as f32),
                point(seg.p3.x as f32, seg.p3.y as f32),
            );
        }
        builder.end(sp.closed);
    }
    builder.build()
}

fn flatten_cubic_3d(seg: &CubicBezier, tol: f64, out: &mut Vec<DVec3>, depth: u8) {
    if depth >= 8 {
        out.push(seg.p3);
        return;
    }
    let chord = seg.p3 - seg.p0;
    let len2 = chord.length_squared();
    let flat = if len2 < 1e-12 {
        (seg.p1 - seg.p0).length() < tol && (seg.p2 - seg.p0).length() < tol
    } else {
        let d1 = (seg.p1 - seg.p0).cross(chord).length_squared() / len2;
        let d2 = (seg.p2 - seg.p0).cross(chord).length_squared() / len2;
        d1 < tol * tol && d2 < tol * tol
    };
    if flat {
        out.push(seg.p3);
    } else {
        let (l, r) = seg.split(0.5);
        flatten_cubic_3d(&l, tol, out, depth + 1);
        flatten_cubic_3d(&r, tol, out, depth + 1);
    }
}

fn tessellate_stroke_3d(
    path: &BezierPath,
    half_width: f32,
    vertices: &mut Vec<VectorVertex>,
    indices: &mut Vec<u32>,
) {
    let hw = half_width as f64;
    for sp in &path.subpaths {
        if sp.segments.is_empty() {
            continue;
        }
        let mut pts = Vec::with_capacity(sp.segments.len() * 4);
        pts.push(sp.segments[0].p0);
        for seg in &sp.segments {
            flatten_cubic_3d(seg, 0.004, &mut pts, 0);
        }
        if pts.len() < 2 {
            continue;
        }
        for w in pts.windows(2) {
            let a = w[0];
            let b = w[1];
            let dir = (b - a).normalize_or_zero();
            if dir.length_squared() < 1e-12 {
                continue;
            }
            let up = if dir.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
            let n1 = dir.cross(up).normalize() * hw;
            let n2 = dir.cross(n1).normalize() * hw;

            for n in [n1, n2] {
                let base = vertices.len() as u32;
                let p0 = a - n;
                let p1 = a + n;
                let p2 = b + n;
                let p3 = b - n;
                vertices.extend_from_slice(&[
                    VectorVertex {
                        pos: [p0.x as f32, p0.y as f32, p0.z as f32],
                    },
                    VectorVertex {
                        pos: [p1.x as f32, p1.y as f32, p1.z as f32],
                    },
                    VectorVertex {
                        pos: [p2.x as f32, p2.y as f32, p2.z as f32],
                    },
                    VectorVertex {
                        pos: [p3.x as f32, p3.y as f32, p3.z as f32],
                    },
                ]);
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }
}

pub fn tessellate_fill(mob: &VMobject) -> TessellatedFill {
    let mut out = TessellatedFill::default();
    if mob.path.is_empty() {
        return out;
    }
    let has_closed = mob.path.subpaths.iter().any(|sp| sp.closed);
    if !has_closed || !is_planar_xy(&mob.path) {
        return out;
    }
    let lyon_path = build_lyon_path(&mob.path);
    let mut buffers: VertexBuffers<VectorVertex, u32> = VertexBuffers::new();
    let mut fill_tess = FillTessellator::new();
    if fill_tess
        .tessellate_path(
            &lyon_path,
            &FillOptions::tolerance(0.0025).with_fill_rule(FillRule::NonZero),
            &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| VectorVertex {
                pos: [v.position().x, v.position().y, 0.0],
            }),
        )
        .is_ok()
    {
        out.vertices = buffers.vertices;
        out.indices = buffers.indices;
    }
    out
}

pub fn tessellate_stroke(mob: &VMobject) -> TessellatedStroke {
    let mut out = TessellatedStroke::default();
    if mob.path.is_empty()
        || mob.style.stroke_width <= 1e-4
        || mob.style.partial_end <= mob.style.partial_start + 1e-5
    {
        return out;
    }
    let stroke_world_w = (mob.style.stroke_width * 0.008).max(0.001);
    let partial_path = if mob.style.partial_start > 1e-5 || mob.style.partial_end < 1.0 - 1e-5 {
        mob.path
            .partial(mob.style.partial_start as f64, mob.style.partial_end as f64)
    } else {
        mob.path.clone()
    };
    if partial_path.is_empty() {
        return out;
    }

    if is_planar_xy(&partial_path) {
        let lyon_path = build_lyon_path(&partial_path);
        let mut buffers: VertexBuffers<VectorVertex, u32> = VertexBuffers::new();
        let mut stroke_tess = StrokeTessellator::new();
        let opts = StrokeOptions::tolerance(0.0025)
            .with_line_width(stroke_world_w)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        if stroke_tess
            .tessellate_path(
                &lyon_path,
                &opts,
                &mut BuffersBuilder::new(&mut buffers, |v: StrokeVertex| VectorVertex {
                    pos: [v.position().x, v.position().y, 0.0],
                }),
            )
            .is_ok()
        {
            out.vertices = buffers.vertices;
            out.indices = buffers.indices;
        }
    } else {
        tessellate_stroke_3d(
            &partial_path,
            stroke_world_w * 0.5,
            &mut out.vertices,
            &mut out.indices,
        );
    }
    out
}
