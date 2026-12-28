//! 3D mesh mobjects: parametric surfaces, spheres, cubes, cylinders, cones, and 3D lines.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, Vec3};

use crate::color::{BLUE_D, Color, GREEN_C, RED_C, WHITE};
use crate::mobject::MobjectId;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex3D {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceMaterial {
    pub color: Color,
    pub secondary_color: Color,
    pub opacity: f32,
    pub checkerboard: bool,
    pub wireframe_color: Option<Color>,
    pub shaded: bool,
}

impl Default for SurfaceMaterial {
    fn default() -> Self {
        Self {
            color: BLUE_D,
            secondary_color: GREEN_C,
            opacity: 0.9,
            checkerboard: false,
            wireframe_color: Some(Color::rgba(1.0, 1.0, 1.0, 0.25)),
            shaded: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MeshGeometry {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
    pub wire_indices: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct Mesh3D {
    pub id: MobjectId,
    pub name: Option<String>,
    pub geometry: Arc<MeshGeometry>,
    pub transform: DMat4,
    pub material: SurfaceMaterial,
    pub visible: bool,
    pub geometry_version: u64,
}

impl Mesh3D {
    pub fn new(vertices: Vec<Vertex3D>, indices: Vec<u32>, wire_indices: Vec<u32>) -> Self {
        Self {
            id: MobjectId::fresh(),
            name: None,
            geometry: Arc::new(MeshGeometry {
                vertices,
                indices,
                wire_indices,
            }),
            transform: DMat4::IDENTITY,
            material: SurfaceMaterial::default(),
            visible: true,
            geometry_version: 1,
        }
    }

    pub fn vertices(&self) -> &[Vertex3D] {
        &self.geometry.vertices
    }

    pub fn indices(&self) -> &[u32] {
        &self.geometry.indices
    }

    pub fn wire_indices(&self) -> &[u32] {
        &self.geometry.wire_indices
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.material.color = color;
        self.material.secondary_color = color;
        self.recolor_uniform(color);
        self
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.material.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn with_wireframe(mut self, color: Option<Color>) -> Self {
        self.material.wireframe_color = color;
        self
    }

    pub fn with_shaded(mut self, shaded: bool) -> Self {
        self.material.shaded = shaded;
        self
    }

    pub fn shift(&mut self, delta: DVec3) {
        self.transform = DMat4::from_translation(delta) * self.transform;
    }

    pub fn shifted(mut self, delta: DVec3) -> Self {
        self.shift(delta);
        self
    }

    pub fn scale(&mut self, factor: f64) {
        self.transform = DMat4::from_scale(DVec3::splat(factor)) * self.transform;
    }

    pub fn scaled(mut self, factor: f64) -> Self {
        self.scale(factor);
        self
    }

    pub fn rotate(&mut self, angle: f64, axis: DVec3) {
        let axis = axis.normalize_or(DVec3::Z);
        self.transform = DMat4::from_axis_angle(axis, angle) * self.transform;
    }

    fn recolor_uniform(&mut self, color: Color) {
        let c = color.to_linear_array();
        let geom = Arc::make_mut(&mut self.geometry);
        for v in &mut geom.vertices {
            v.color = c;
        }
        self.geometry_version = self.geometry_version.wrapping_add(1);
    }
}

/// Parametric 3D surface `(u, v) -> DVec3` with optional height/parameter colormap.
pub struct Surface3D;

impl Surface3D {
    pub fn build<F>(
        u_range: (f64, f64),
        v_range: (f64, f64),
        u_res: usize,
        v_res: usize,
        func: F,
    ) -> Mesh3D
    where
        F: Fn(f64, f64) -> DVec3,
    {
        Self::build_colored(u_range, v_range, u_res, v_res, func, |_, _, p| {
            let t = ((p.z + 2.0) * 0.25).clamp(0.0, 1.0) as f32;
            BLUE_D.lerp(RED_C, t)
        })
    }

    pub fn build_colored<F, C>(
        u_range: (f64, f64),
        v_range: (f64, f64),
        u_res: usize,
        v_res: usize,
        func: F,
        color_fn: C,
    ) -> Mesh3D
    where
        F: Fn(f64, f64) -> DVec3,
        C: Fn(f64, f64, DVec3) -> Color,
    {
        let nu = u_res.max(2);
        let nv = v_res.max(2);
        let rows = nu + 1;
        let cols = nv + 1;
        let mut pts = Vec::with_capacity(rows * cols);
        let mut colors = Vec::with_capacity(rows * cols);

        for i in 0..rows {
            let u = u_range.0 + (u_range.1 - u_range.0) * (i as f64 / nu as f64);
            for j in 0..cols {
                let v = v_range.0 + (v_range.1 - v_range.0) * (j as f64 / nv as f64);
                let p = func(u, v);
                pts.push(p);
                colors.push(color_fn(u, v, p));
            }
        }

        let idx = |i: usize, j: usize| -> usize { i * cols + j };
        let mut vertices = Vec::with_capacity(rows * cols);
        for i in 0..rows {
            for j in 0..cols {
                let p = pts[idx(i, j)];
                let pu0 = pts[idx(i.saturating_sub(1), j)];
                let pu1 = pts[idx((i + 1).min(nu), j)];
                let pv0 = pts[idx(i, j.saturating_sub(1))];
                let pv1 = pts[idx(i, (j + 1).min(nv))];
                let du = pu1 - pu0;
                let dv = pv1 - pv0;
                let n = du.cross(dv).normalize_or(DVec3::Z);
                vertices.push(Vertex3D {
                    position: [p.x as f32, p.y as f32, p.z as f32],
                    normal: [n.x as f32, n.y as f32, n.z as f32],
                    color: colors[idx(i, j)].to_linear_array(),
                });
            }
        }

        let mut indices = Vec::with_capacity(nu * nv * 6);
        let mut wire_indices = Vec::with_capacity(nu * nv * 4);
        for i in 0..nu {
            for j in 0..nv {
                let a = idx(i, j) as u32;
                let b = idx(i + 1, j) as u32;
                let c = idx(i + 1, j + 1) as u32;
                let d = idx(i, j + 1) as u32;
                indices.extend_from_slice(&[a, b, c, a, c, d]);
                wire_indices.extend_from_slice(&[a, b, a, d]);
            }
        }
        for i in 0..nu {
            wire_indices.extend_from_slice(&[idx(i, nv) as u32, idx(i + 1, nv) as u32]);
        }
        for j in 0..nv {
            wire_indices.extend_from_slice(&[idx(nu, j) as u32, idx(nu, j + 1) as u32]);
        }

        Mesh3D::new(vertices, indices, wire_indices)
    }
}

pub struct Sphere;
impl Sphere {
    pub fn new(radius: f64, u_res: usize, v_res: usize) -> Mesh3D {
        use std::f64::consts::{PI, TAU};
        Surface3D::build_colored(
            (0.0, TAU),
            (0.001, PI - 0.001),
            u_res,
            v_res,
            |u, v| {
                DVec3::new(
                    radius * v.sin() * u.cos(),
                    radius * v.sin() * u.sin(),
                    radius * v.cos(),
                )
            },
            |_, _, _| BLUE_D,
        )
    }
}

pub struct Torus;
impl Torus {
    pub fn new(major_radius: f64, minor_radius: f64, u_res: usize, v_res: usize) -> Mesh3D {
        use std::f64::consts::TAU;
        Surface3D::build_colored(
            (0.0, TAU),
            (0.0, TAU),
            u_res,
            v_res,
            |u, v| {
                let r = major_radius + minor_radius * v.cos();
                DVec3::new(r * u.cos(), r * u.sin(), minor_radius * v.sin())
            },
            |u, _, _| {
                let t = (0.5 + 0.5 * u.sin()) as f32;
                BLUE_D.lerp(GREEN_C, t)
            },
        )
    }
}

pub struct Prism;
impl Prism {
    pub fn new(dimensions: DVec3) -> Mesh3D {
        let hx = (dimensions.x * 0.5) as f32;
        let hy = (dimensions.y * 0.5) as f32;
        let hz = (dimensions.z * 0.5) as f32;
        let c = BLUE_D.to_linear_array();
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            ([0.0, 0.0, 1.0], [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]]),
            ([0.0, 0.0, -1.0], [[hx, -hy, -hz], [-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz]]),
            ([1.0, 0.0, 0.0], [[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]]),
            ([-1.0, 0.0, 0.0], [[-hx, -hy, -hz], [-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz]]),
            ([0.0, 1.0, 0.0], [[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]]),
            ([0.0, -1.0, 0.0], [[-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [-hx, -hy, hz]]),
        ];
        let mut vertices = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);
        let mut wire = Vec::with_capacity(48);
        for (f_idx, (n, corners)) in faces.iter().enumerate() {
            let base = (f_idx * 4) as u32;
            for p in corners {
                vertices.push(Vertex3D {
                    position: *p,
                    normal: *n,
                    color: c,
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            wire.extend_from_slice(&[
                base,
                base + 1,
                base + 1,
                base + 2,
                base + 2,
                base + 3,
                base + 3,
                base,
            ]);
        }
        Mesh3D::new(vertices, indices, wire)
    }
}

pub struct Cube;
impl Cube {
    pub fn new(side_length: f64) -> Mesh3D {
        Prism::new(DVec3::splat(side_length))
    }
}

pub struct Cylinder;
impl Cylinder {
    pub fn new(radius: f64, height: f64, radial_res: usize) -> Mesh3D {
        use std::f64::consts::TAU;
        let n = radial_res.max(8);
        let hh = height * 0.5;
        let mut surf = Surface3D::build_colored(
            (0.0, TAU),
            (-hh, hh),
            n,
            4,
            |u, v| DVec3::new(radius * u.cos(), radius * u.sin(), v),
            |_, _, _| BLUE_D,
        );
        // Add top & bottom endcaps cleanly
        let geom = Arc::make_mut(&mut surf.geometry);
        let c = BLUE_D.to_linear_array();
        for &(z, nz) in &[(-hh, -1.0_f32), (hh, 1.0_f32)] {
            let center_idx = geom.vertices.len() as u32;
            geom.vertices.push(Vertex3D {
                position: [0.0, 0.0, z as f32],
                normal: [0.0, 0.0, nz],
                color: c,
            });
            for i in 0..=n {
                let a = TAU * i as f64 / n as f64;
                geom.vertices.push(Vertex3D {
                    position: [(radius * a.cos()) as f32, (radius * a.sin()) as f32, z as f32],
                    normal: [0.0, 0.0, nz],
                    color: c,
                });
            }
            for i in 0..n as u32 {
                if nz > 0.0 {
                    geom.indices
                        .extend_from_slice(&[center_idx, center_idx + 1 + i, center_idx + 2 + i]);
                } else {
                    geom.indices
                        .extend_from_slice(&[center_idx, center_idx + 2 + i, center_idx + 1 + i]);
                }
            }
        }
        surf
    }
}

pub struct Cone;
impl Cone {
    pub fn new(base_radius: f64, height: f64, radial_res: usize) -> Mesh3D {
        use std::f64::consts::TAU;
        let n = radial_res.max(8);
        Surface3D::build_colored(
            (0.0, TAU),
            (0.0, height),
            n,
            4,
            |u, v| {
                let r = base_radius * (1.0 - v / height.max(1e-6));
                DVec3::new(r * u.cos(), r * u.sin(), v)
            },
            |_, _, _| BLUE_D,
        )
    }
}

pub struct Line3D;
impl Line3D {
    pub fn new(start: DVec3, end: DVec3, thickness: f64, color: Color) -> Mesh3D {
        use std::f64::consts::TAU;
        let diff = end - start;
        let len = diff.length().max(1e-6);
        let dir = diff / len;
        let up = if dir.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
        let b1 = dir.cross(up).normalize();
        let b2 = dir.cross(b1).normalize();
        Surface3D::build_colored(
            (0.0, len),
            (0.0, TAU),
            2,
            10,
            |u, v| start + dir * u + (b1 * v.cos() + b2 * v.sin()) * thickness,
            |_, _, _| color,
        )
        .with_wireframe(None)
    }
}

pub struct Arrow3D;
impl Arrow3D {
    pub fn new(start: DVec3, end: DVec3, thickness: f64, color: Color) -> Mesh3D {
        use std::f64::consts::TAU;
        let diff = end - start;
        let len = diff.length().max(1e-6);
        let dir = diff / len;
        let up = if dir.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
        let b1 = dir.cross(up).normalize();
        let b2 = dir.cross(b1).normalize();
        let cone_len = (thickness * 5.0).min(len * 0.35);
        let shaft_len = (len - cone_len).max(0.0);

        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let c = color.to_linear_array();
        let segs = 12usize;

        let push_ring = |vertices: &mut Vec<Vertex3D>, pos: DVec3, r: f64, n_z: f64| {
            for j in 0..=segs {
                let a = TAU * j as f64 / segs as f64;
                let radial = b1 * a.cos() + b2 * a.sin();
                let p = pos + radial * r;
                let n = (radial + dir * n_z).normalize_or(Vec3::Z.into());
                vertices.push(Vertex3D {
                    position: [p.x as f32, p.y as f32, p.z as f32],
                    normal: [n.x as f32, n.y as f32, n.z as f32],
                    color: c,
                });
            }
        };

        let connect_rings = |indices: &mut Vec<u32>, r0: u32, r1: u32| {
            let stride = (segs + 1) as u32;
            for j in 0..segs as u32 {
                let a = r0 * stride + j;
                let b = r0 * stride + j + 1;
                let c_i = r1 * stride + j + 1;
                let d = r1 * stride + j;
                indices.extend_from_slice(&[a, b, c_i, a, c_i, d]);
            }
        };

        push_ring(&mut vertices, start, thickness, 0.0);
        push_ring(&mut vertices, start + dir * shaft_len, thickness, 0.0);
        connect_rings(&mut indices, 0, 1);

        push_ring(&mut vertices, start + dir * shaft_len, thickness * 2.6, 0.3);
        push_ring(&mut vertices, end, 0.0, 0.6);
        connect_rings(&mut indices, 2, 3);

        Mesh3D::new(vertices, indices, Vec::new())
            .with_color(color)
            .with_wireframe(None)
    }

    pub fn white(start: DVec3, end: DVec3) -> Mesh3D {
        Self::new(start, end, 0.025, WHITE)
    }
}
