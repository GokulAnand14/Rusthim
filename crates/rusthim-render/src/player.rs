//! Interactive real-time preview window (`winit` + `wgpu` + `egui` HUD).
//! Supports scrubbing, play/pause, speed control, mouse 3D camera orbit/pan/zoom, and telemetry.

use std::sync::Arc;
use std::time::Instant;

use rusthim_anim::Scene;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::gpu::{GpuRenderer, RenderError, RenderStats};

pub fn run_preview(scene: Scene) -> Result<(), RenderError> {
    let event_loop = EventLoop::new().map_err(|e| RenderError::EventLoop(e.to_string()))?;
    let mut app = PreviewApp::new(scene);
    event_loop
        .run_app(&mut app)
        .map_err(|e| RenderError::EventLoop(e.to_string()))
}

struct GpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: GpuRenderer,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    adapter_name: String,
}

struct PreviewApp {
    scene: Scene,
    gpu: Option<GpuState>,
    playing: bool,
    looping: bool,
    speed: f64,
    time: f64,
    last_tick: Instant,
    fps_ema: f64,
    frame_ms_ema: f64,
    last_stats: RenderStats,

    // Interactive camera override offsets layered on top of evaluated scene camera
    cam_orbit_theta: f64,
    cam_orbit_phi: f64,
    cam_zoom_mul: f64,
    cam_pan: glam::DVec3,
    left_dragging: bool,
    right_dragging: bool,
    last_cursor: Option<(f64, f64)>,
}

impl PreviewApp {
    fn new(scene: Scene) -> Self {
        Self {
            scene,
            gpu: None,
            playing: true,
            looping: true,
            speed: 1.0,
            time: 0.0,
            last_tick: Instant::now(),
            fps_ema: 60.0,
            frame_ms_ema: 16.0,
            last_stats: RenderStats::default(),
            cam_orbit_theta: 0.0,
            cam_orbit_phi: 0.0,
            cam_zoom_mul: 1.0,
            cam_pan: glam::DVec3::ZERO,
            left_dragging: false,
            right_dragging: false,
            last_cursor: None,
        }
    }

    fn reset_camera_override(&mut self) {
        self.cam_orbit_theta = 0.0;
        self.cam_orbit_phi = 0.0;
        self.cam_zoom_mul = 1.0;
        self.cam_pan = glam::DVec3::ZERO;
    }

    fn init_gpu(&mut self, event_loop: &ActiveEventLoop) -> Result<(), RenderError> {
        let attrs = Window::default_attributes()
            .with_title(format!("Rusthim — {}", self.scene.name))
            .with_inner_size(LogicalSize::new(1440.0, 860.0));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .map_err(|e| RenderError::EventLoop(e.to_string()))?,
        );

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(window.clone()),
        ));
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|_| RenderError::NoAdapter)?;

        let adapter_name = adapter.get_info().name;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let renderer = GpuRenderer::new(&device, format, config.width, config.height);
        let egui_ctx = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let egui_renderer =
            egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default());

        self.gpu = Some(GpuState {
            window,
            surface,
            device,
            queue,
            config,
            renderer,
            egui_ctx,
            egui_state,
            egui_renderer,
            adapter_name,
        });
        Ok(())
    }

    fn render_frame(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64().min(0.1);
        self.last_tick = now;

        let total_dur = self.scene.total_duration();
        if self.playing {
            self.time += dt * self.speed;
            if self.time >= total_dur {
                if self.looping {
                    self.time %= total_dur;
                } else {
                    self.time = total_dur;
                    self.playing = false;
                }
            }
        }

        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };

        let frame_start = Instant::now();
        let mut eval_state = self.scene.evaluate_at(self.time);
        if self.cam_orbit_theta.abs() > 1e-6 || self.cam_orbit_phi.abs() > 1e-6 {
            eval_state
                .camera
                .orbit(self.cam_orbit_theta, self.cam_orbit_phi);
        }
        if (self.cam_zoom_mul - 1.0).abs() > 1e-6 {
            eval_state.camera.zoom(self.cam_zoom_mul);
        }
        if self.cam_pan.length_squared() > 1e-9 {
            eval_state.camera.frame_center += self.cam_pan;
        }

        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("preview_encoder"),
            });

        let stats = gpu.renderer.render_state(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &view,
            &eval_state,
            gpu.config.width,
            gpu.config.height,
        );
        self.last_stats = stats;

        // Build egui transport & telemetry HUD
        let raw_input = gpu.egui_state.take_egui_input(&gpu.window);
        let mut reset_cam_clicked = false;
        let full_output = gpu.egui_ctx.run_ui(raw_input, |ui| {
            let ctx = ui.ctx().clone();
            // Telemetry pill (top-right)
            egui::Area::new(egui::Id::unique("telemetry"))
                .anchor(egui::Align2::RIGHT_TOP, [-12.0, 12.0])
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgba_unmultiplied(14, 17, 25, 210))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(55, 65, 85)))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    egui::Color32::from_rgb(88, 196, 221),
                                    format!("{:.0} FPS", self.fps_ema),
                                );
                                ui.separator();
                                ui.label(format!("{:.2} ms", self.frame_ms_ema));
                                ui.separator();
                                ui.label(format!("{} tris", self.last_stats.triangles));
                                ui.separator();
                                ui.label(format!("{} draws", self.last_stats.draw_calls));
                            });
                            ui.small(format!(
                                "{}  |  Drag: 3D Orbit  •  Right-Drag: Pan  •  Scroll: Zoom  •  R: Reset",
                                gpu.adapter_name
                            ));
                        });
                });

            // Bottom transport bar
            egui::Area::new(egui::Id::unique("transport"))
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -14.0])
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgba_unmultiplied(14, 17, 25, 225))
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(60, 72, 95)))
                        .show(ui, |ui| {
                            ui.set_min_width(720.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .button(if self.playing { "⏸ Pause" } else { "▶ Play" })
                                    .clicked()
                                {
                                    self.playing = !self.playing;
                                }
                                if ui.button("⏮").clicked() {
                                    self.time = 0.0;
                                }
                                if ui.button("◀").clicked() {
                                    self.playing = false;
                                    self.time = (self.time - 1.0 / 60.0).max(0.0);
                                }
                                if ui.button("▶|").clicked() {
                                    self.playing = false;
                                    self.time = (self.time + 1.0 / 60.0).min(total_dur);
                                }

                                let mut t_edit = self.time;
                                let slider = egui::Slider::new(&mut t_edit, 0.0..=total_dur)
                                    .show_value(false)
                                    .trailing_fill(true);
                                ui.spacing_mut().slider_width = 280.0;
                                if ui.add(slider).changed() {
                                    self.time = t_edit;
                                    self.playing = false;
                                }

                                ui.monospace(format!("{:.2}s / {:.2}s", self.time, total_dur));
                                ui.checkbox(&mut self.looping, "Loop");

                                for &sp in &[0.5, 1.0, 2.0, 4.0] {
                                    if ui
                                        .selectable_label((self.speed - sp).abs() < 0.01, format!("{sp}x"))
                                        .clicked()
                                    {
                                        self.speed = sp;
                                    }
                                }

                                if ui.button("Reset Cam").clicked() {
                                    reset_cam_clicked = true;
                                }
                            });
                        });
                });
        });

        gpu.egui_state
            .handle_platform_output(&gpu.window, full_output.platform_output);

        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [gpu.config.width, gpu.config.height],
            pixels_per_point: gpu.window.scale_factor() as f32,
        };
        let paint_jobs = gpu
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        for (id, deltas) in &full_output.textures_delta.set {
            for delta in deltas {
                gpu.egui_renderer
                    .update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
        let extra_cmds = gpu.egui_renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &paint_jobs,
            &screen_desc,
        );

        {
            let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui_overlay"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut rpass_static = rpass.forget_lifetime();
            gpu.egui_renderer
                .render(&mut rpass_static, &paint_jobs, &screen_desc);
        }

        for id in &full_output.textures_delta.free {
            gpu.egui_renderer.free_texture(id);
        }

        let mut cmds = extra_cmds;
        cmds.push(encoder.finish());
        gpu.queue.submit(cmds);
        gpu.queue.present(frame);

        if reset_cam_clicked {
            self.reset_camera_override();
        }

        let frame_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
        self.frame_ms_ema = self.frame_ms_ema * 0.9 + frame_ms * 0.1;
        if dt > 1e-5 {
            self.fps_ema = self.fps_ema * 0.9 + (1.0 / dt) * 0.1;
        }
        if let Some(g) = &self.gpu {
            g.window.request_redraw();
        }
    }
}

impl ApplicationHandler for PreviewApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_none() {
            if let Err(e) = self.init_gpu(event_loop) {
                eprintln!("[rusthim-render] Failed to initialize preview window: {e}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let mut consumed = false;
        if let Some(gpu) = self.gpu.as_mut() {
            let resp = gpu.egui_state.on_window_event(&gpu.window, &event);
            consumed = resp.consumed;
        }

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    if new_size.width > 0 && new_size.height > 0 {
                        gpu.config.width = new_size.width;
                        gpu.config.height = new_size.height;
                        gpu.surface.configure(&gpu.device, &gpu.config);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match code {
                        KeyCode::Space => self.playing = !self.playing,
                        KeyCode::KeyR => self.reset_camera_override(),
                        KeyCode::Home => self.time = 0.0,
                        KeyCode::ArrowLeft => {
                            self.playing = false;
                            self.time = (self.time - 1.0 / 60.0).max(0.0);
                        }
                        KeyCode::ArrowRight => {
                            self.playing = false;
                            self.time = (self.time + 1.0 / 60.0).min(self.scene.total_duration());
                        }
                        KeyCode::Escape => event_loop.exit(),
                        _ => {}
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } if !consumed => {
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => self.left_dragging = pressed,
                    MouseButton::Right | MouseButton::Middle => self.right_dragging = pressed,
                    _ => {}
                }
                if !pressed {
                    self.last_cursor = None;
                }
            }
            WindowEvent::CursorMoved { position, .. } if !consumed => {
                if let Some((lx, ly)) = self.last_cursor {
                    let dx = position.x - lx;
                    let dy = position.y - ly;
                    if self.left_dragging {
                        self.cam_orbit_theta -= dx * 0.006;
                        self.cam_orbit_phi = (self.cam_orbit_phi + dy * 0.006).clamp(-1.5, 2.5);
                    } else if self.right_dragging {
                        self.cam_pan += glam::DVec3::new(-dx * 0.012, dy * 0.012, 0.0);
                    }
                }
                self.last_cursor = Some((position.x, position.y));
            }
            WindowEvent::MouseWheel { delta, .. } if !consumed => {
                let scroll = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y * 0.01,
                };
                self.cam_zoom_mul = (self.cam_zoom_mul * (1.0 - scroll * 0.08)).clamp(0.1, 10.0);
            }
            WindowEvent::RedrawRequested => self.render_frame(),
            _ => {}
        }
    }
}
