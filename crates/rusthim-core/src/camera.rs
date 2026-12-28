//! Camera model matching Manim's 2D frame and ThreeDCamera spherical coordinates.

use std::f64::consts::FRAC_PI_2;

use glam::{DMat4, DVec3, Mat4};

use crate::color::{BG_DARK, Color};

#[derive(Debug, Clone)]
pub struct Camera {
    pub frame_center: DVec3,
    pub frame_height: f64,
    /// Polar angle from +Z axis in radians (`0.0` = top-down 2D XY plane).
    pub phi: f64,
    /// Azimuthal angle in XY plane in radians (`-PI/2` = standard +X right, +Y up).
    pub theta: f64,
    /// Roll angle around view axis in radians.
    pub gamma: f64,
    /// Distance from `frame_center` along camera view axis.
    pub focal_distance: f64,
    /// Perspective vertical field of view in radians (when `orthographic == false`).
    pub fov_y_rad: f64,
    pub orthographic: bool,
    pub background_color: Color,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            frame_center: DVec3::ZERO,
            frame_height: 8.0,
            phi: 0.0,
            theta: -FRAC_PI_2,
            gamma: 0.0,
            focal_distance: 20.0,
            fov_y_rad: 2.0 * (4.0_f64 / 20.0_f64).atan(),
            orthographic: true,
            background_color: BG_DARK,
        }
    }
}

impl Camera {
    pub fn new_2d() -> Self {
        Self::default()
    }

    pub fn new_3d(phi: f64, theta: f64) -> Self {
        Self {
            phi,
            theta,
            orthographic: false,
            focal_distance: 14.0,
            fov_y_rad: 40.0_f64.to_radians(),
            ..Self::default()
        }
    }

    pub fn frame_width(&self, aspect: f64) -> f64 {
        self.frame_height * aspect.max(0.01)
    }

    pub fn orbit(&mut self, d_theta: f64, d_phi: f64) {
        self.theta += d_theta;
        self.phi = (self.phi + d_phi).clamp(0.0, std::f64::consts::PI);
        if self.phi > 1e-4 && self.orthographic {
            self.orthographic = false;
        }
    }

    pub fn zoom(&mut self, factor: f64) {
        let factor = factor.clamp(0.05, 20.0);
        self.frame_height = (self.frame_height * factor).clamp(0.2, 200.0);
        self.focal_distance = (self.focal_distance * factor).clamp(1.0, 400.0);
    }

    pub fn pan_screen(&mut self, dx_world: f64, dy_world: f64) {
        let rot = self.rotation_matrix();
        let right = rot.x_axis.truncate();
        let up = rot.y_axis.truncate();
        self.frame_center += right * dx_world + up * dy_world;
    }

    pub fn reset_2d(&mut self) {
        *self = Self::default();
    }

    pub fn rotation_matrix(&self) -> DMat4 {
        DMat4::from_rotation_z(self.theta + FRAC_PI_2)
            * DMat4::from_rotation_x(self.phi)
            * DMat4::from_rotation_z(self.gamma)
    }

    pub fn view_matrix(&self) -> DMat4 {
        let dist = if self.orthographic {
            self.focal_distance
        } else {
            // Keep `frame_height` consistent at the focal plane (`frame_center`).
            (self.frame_height * 0.5) / (self.fov_y_rad * 0.5).tan()
        };
        let cam_to_world = DMat4::from_translation(self.frame_center)
            * self.rotation_matrix()
            * DMat4::from_translation(DVec3::new(0.0, 0.0, dist));
        cam_to_world.inverse()
    }

    pub fn projection_matrix(&self, aspect: f64) -> DMat4 {
        let aspect = aspect.max(0.01);
        if self.orthographic {
            let hh = self.frame_height * 0.5;
            let hw = hh * aspect;
            DMat4::orthographic_rh(-hw, hw, -hh, hh, 0.05, 500.0)
        } else {
            DMat4::perspective_rh(self.fov_y_rad, aspect, 0.05, 500.0)
        }
    }

    pub fn view_projection_f32(&self, aspect: f64) -> Mat4 {
        (self.projection_matrix(aspect) * self.view_matrix()).as_mat4()
    }

    pub fn fixed_in_frame_projection_f32(&self, aspect: f64) -> Mat4 {
        let hh = 4.0_f64;
        let hw = hh * aspect.max(0.01);
        DMat4::orthographic_rh(-hw, hw, -hh, hh, -100.0, 100.0).as_mat4()
    }

    pub fn eye_position_f32(&self) -> [f32; 3] {
        let dist = if self.orthographic {
            self.focal_distance
        } else {
            (self.frame_height * 0.5) / (self.fov_y_rad * 0.5).tan()
        };
        let eye = self.frame_center
            + (self.rotation_matrix() * DVec3::new(0.0, 0.0, dist).extend(0.0)).truncate();
        [eye.x as f32, eye.y as f32, eye.z as f32]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_2d_camera_maps_center_and_bounds() {
        let cam = Camera::default();
        let vp = cam.view_projection_f32(16.0 / 9.0);
        let p = vp.project_point3(glam::Vec3::new(0.0, 4.0, 0.0));
        assert!((p.y - 1.0).abs() < 1e-4);
    }
}
