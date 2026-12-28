//! Triple-buffered async GPU-to-FFmpeg exporter (MP4/GIF), PNG snapshotter,
//! storyboard + 2D layout inspector, and GPU throughput benchmark runner.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Instant;

use rusthim_anim::Scene;

use crate::gpu::{GpuRenderer, RenderError, create_headless_device};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderQuality {
    Low,    // 854x480 @ 15fps
    Medium, // 1280x720 @ 30fps
    High,   // 1920x1080 @ 60fps
    Ultra,  // 3840x2160 @ 60fps
    Custom { width: u32, height: u32, fps: u32 },
}

impl RenderQuality {
    pub fn params(self) -> (u32, u32, u32) {
        match self {
            Self::Low => (854, 480, 15),
            Self::Medium => (1280, 720, 30),
            Self::High => (1920, 1080, 60),
            Self::Ultra => (3840, 2160, 60),
            Self::Custom { width, height, fps } => (width.max(16), height.max(16), fps.max(1)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodePreset {
    Ultrafast,
    Superfast,
    Veryfast,
    Fast,
    Medium,
}

impl EncodePreset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ultrafast => "ultrafast",
            Self::Superfast => "superfast",
            Self::Veryfast => "veryfast",
            Self::Fast => "fast",
            Self::Medium => "medium",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoEncoder {
    Auto,
    Libx264,
    Nvenc,
}

#[derive(Debug, Clone, Copy)]
pub struct ExportOptions {
    pub quality: RenderQuality,
    pub preset: EncodePreset,
    pub encoder: VideoEncoder,
    pub crf: u8,
    pub show_progress: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            quality: RenderQuality::High,
            preset: EncodePreset::Fast,
            encoder: VideoEncoder::Auto,
            crf: 18,
            show_progress: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportReport {
    pub total_frames: u32,
    pub duration_secs: f64,
    pub wall_secs: f64,
    pub effective_fps: f64,
    pub adapter_name: String,
    pub encoder_used: String,
    pub width: u32,
    pub height: u32,
    pub target_fps: u32,
}

#[derive(Debug, Clone)]
pub struct BenchmarkReport {
    pub frames: u32,
    pub width: u32,
    pub height: u32,
    pub wall_secs: f64,
    pub avg_fps: f64,
    pub avg_eval_ms: f64,
    pub avg_gpu_ms: f64,
    pub adapter_name: String,
}

#[derive(Debug, Clone)]
pub struct LayoutIssue {
    pub time: f64,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct InspectReport {
    pub sampled_times: Vec<f64>,
    pub issues: Vec<LayoutIssue>,
    pub storyboard_width: u32,
    pub storyboard_height: u32,
}

fn resolve_encoder(req: VideoEncoder, _adapter_name: &str) -> (&'static str, bool) {
    match req {
        VideoEncoder::Auto | VideoEncoder::Libx264 => ("libx264", false),
        VideoEncoder::Nvenc => ("h264_nvenc", true),
    }
}

pub fn export_mp4(
    scene: &Scene,
    output: impl AsRef<Path>,
    quality: RenderQuality,
    show_progress: bool,
) -> Result<ExportReport, RenderError> {
    export_video(
        scene,
        output,
        ExportOptions {
            quality,
            show_progress,
            ..Default::default()
        },
    )
}

pub fn export_video(
    scene: &Scene,
    output: impl AsRef<Path>,
    opts: ExportOptions,
) -> Result<ExportReport, RenderError> {
    let out_path = output.as_ref();
    let is_gif = out_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("gif"))
        .unwrap_or(false);

    let (width, height, fps) = opts.quality.params();
    let width = width & !1;
    let height = height & !1;

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let (device, queue, info) = create_headless_device()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = GpuRenderer::new(&device, format, width, height);

    const RING_LEN: usize = 3;
    let targets: Vec<wgpu::Texture> = (0..RING_LEN)
        .map(|_| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("headless_resolve"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        })
        .collect();
    let views: Vec<wgpu::TextureView> = targets
        .iter()
        .map(|t| t.create_view(&Default::default()))
        .collect();

    let unpadded_bytes_per_row = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
    let buffer_size = (padded_bytes_per_row * height) as u64;

    let stagings: Vec<wgpu::Buffer> = (0..RING_LEN)
        .map(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback_staging"),
                size: buffer_size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })
        .collect();

    let (enc_name, is_nvenc) = if is_gif {
        ("gif_palette", false)
    } else {
        resolve_encoder(opts.encoder, &info.name)
    };

    let size_arg = format!("{width}x{height}");
    let fps_arg = fps.to_string();
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &size_arg,
        "-r",
        &fps_arg,
        "-i",
        "-",
    ]);

    if is_gif {
        cmd.args([
            "-vf",
            "split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3",
        ]);
    } else if is_nvenc {
        let cq = opts.crf.to_string();
        let nv_preset = match opts.preset {
            EncodePreset::Ultrafast | EncodePreset::Superfast => "p1",
            EncodePreset::Veryfast => "p2",
            EncodePreset::Fast => "p4",
            EncodePreset::Medium => "p5",
        };
        cmd.args([
            "-c:v",
            "h264_nvenc",
            "-preset",
            nv_preset,
            "-rc",
            "vbr",
            "-cq",
            &cq,
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ]);
    } else {
        let crf_arg = opts.crf.to_string();
        cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            opts.preset.as_str(),
            "-crf",
            &crf_arg,
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ]);
    }

    let mut child = cmd
        .arg(out_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RenderError::FfmpegMissing
            } else {
                RenderError::Io(e)
            }
        })?;

    let mut stdin = child.stdin.take().expect("ffmpeg stdin piped");
    let frame_bytes = (width * height * 4) as usize;

    // Dedicated writer thread + buffer pool to overlap FFmpeg I/O & H.264 encoding with GPU rendering.
    let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(4);
    let (pool_tx, pool_rx) = mpsc::channel::<Vec<u8>>();
    for _ in 0..6 {
        let _ = pool_tx.send(vec![0u8; frame_bytes]);
    }

    let writer_handle = std::thread::spawn(move || -> std::io::Result<()> {
        while let Ok(buf) = frame_rx.recv() {
            stdin.write_all(&buf)?;
            let _ = pool_tx.send(buf);
        }
        stdin.flush()?;
        Ok(())
    });

    let total_duration = scene.total_duration();
    let total_frames = ((total_duration * fps as f64).ceil() as u32).max(1);
    let mut pending: [Option<mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>>; RING_LEN] =
        [None, None, None];
    let mut written_frames = 0u32;
    let t0 = Instant::now();

    let drain_slot = |slot: usize,
                      pending: &mut [Option<mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>>;
                               RING_LEN],
                      written_frames: &mut u32| {
        if let Some(rx) = pending[slot].take() {
            while rx.try_recv().is_err() {
                let _ = device.poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: None,
                });
                if let Ok(res) = rx.recv() {
                    if res.is_err() {
                        return;
                    }
                    break;
                }
            }
            let slice = stagings[slot].slice(..);
            if let Ok(mapped) = slice.get_mapped_range() {
                let mut buf = pool_rx
                    .try_recv()
                    .unwrap_or_else(|_| vec![0u8; frame_bytes]);
                if padded_bytes_per_row == unpadded_bytes_per_row {
                    buf[..frame_bytes].copy_from_slice(&mapped[..frame_bytes]);
                } else {
                    for row in 0..height as usize {
                        let src_off = row * padded_bytes_per_row as usize;
                        let dst_off = row * unpadded_bytes_per_row as usize;
                        buf[dst_off..dst_off + unpadded_bytes_per_row as usize].copy_from_slice(
                            &mapped[src_off..src_off + unpadded_bytes_per_row as usize],
                        );
                    }
                }
                drop(mapped);
                stagings[slot].unmap();
                let _ = frame_tx.send(buf);
                *written_frames += 1;
                if opts.show_progress
                    && (*written_frames % 15 == 0 || *written_frames == total_frames)
                {
                    let elapsed = t0.elapsed().as_secs_f64().max(1e-4);
                    let cur_fps = *written_frames as f64 / elapsed;
                    eprint!(
                        "\rRendering [{}/{}] {:.1}% ({:.1} fps)   ",
                        *written_frames,
                        total_frames,
                        *written_frames as f64 / total_frames as f64 * 100.0,
                        cur_fps
                    );
                }
            } else {
                stagings[slot].unmap();
            }
        }
    };

    for frame_idx in 0..total_frames {
        let slot = (frame_idx as usize) % RING_LEN;
        if frame_idx >= RING_LEN as u32 {
            drain_slot(slot, &mut pending, &mut written_frames);
        }

        let t = (frame_idx as f64 / fps as f64).min(total_duration);
        let state = scene.evaluate_at(t);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("export_enc"),
        });
        renderer.render_state(
            &device,
            &queue,
            &mut encoder,
            &views[slot],
            &state,
            width,
            height,
        );
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &targets[slot],
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &stagings[slot],
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));

        let (tx, rx) = mpsc::channel();
        stagings[slot]
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |res| {
                let _ = tx.send(res);
            });
        pending[slot] = Some(rx);
        let _ = device.poll(wgpu::PollType::Poll);
    }

    let remaining = total_frames.min(RING_LEN as u32);
    let first_uncollected = total_frames - remaining;
    for f in first_uncollected..total_frames {
        let slot = (f as usize) % RING_LEN;
        drain_slot(slot, &mut pending, &mut written_frames);
    }

    if opts.show_progress {
        eprintln!();
    }

    drop(frame_tx);
    let write_res = writer_handle
        .join()
        .unwrap_or_else(|_| Err(std::io::Error::other("writer thread panicked")));
    let out = child.wait_with_output()?;
    write_res?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed(
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ));
    }

    let wall_secs = t0.elapsed().as_secs_f64();
    Ok(ExportReport {
        total_frames,
        duration_secs: total_duration,
        wall_secs,
        effective_fps: total_frames as f64 / wall_secs.max(1e-4),
        adapter_name: info.name,
        encoder_used: enc_name.to_string(),
        width,
        height,
        target_fps: fps,
    })
}

fn render_single_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut GpuRenderer,
    scene: &Scene,
    t: f64,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let target_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("snap_resolve"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: renderer.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target_tex.create_view(&Default::default());
    let unpadded = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snap_staging"),
        size: (padded * height) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let state = scene.evaluate_at(t);
    let mut enc = device.create_command_encoder(&Default::default());
    renderer.render_state(device, queue, &mut enc, &target_view, &state, width, height);
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(enc.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    let mut out = vec![0u8; (width * height * 4) as usize];
    if rx.recv().ok().and_then(|r| r.ok()).is_some() {
        if let Ok(mapped) = slice.get_mapped_range() {
            for row in 0..height as usize {
                let s = row * padded as usize;
                let d = row * unpadded as usize;
                out[d..d + unpadded as usize].copy_from_slice(&mapped[s..s + unpadded as usize]);
            }
            drop(mapped);
        }
        staging.unmap();
    }
    out
}

fn write_png_rgba(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), RenderError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(path)?;
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    Ok(())
}

/// Renders a crisp single-frame PNG snapshot at timestamp `t`.
pub fn render_png(
    scene: &Scene,
    t: f64,
    output: impl AsRef<Path>,
    width: u32,
    height: u32,
) -> Result<(), RenderError> {
    let (device, queue, _) = create_headless_device()?;
    let mut renderer = GpuRenderer::new(&device, wgpu::TextureFormat::Rgba8UnormSrgb, width, height);
    let rgba = render_single_rgba(&device, &queue, &mut renderer, scene, t, width, height);
    write_png_rgba(output.as_ref(), width, height, &rgba)
}

/// Generates a multi-panel storyboard PNG at every segment end and reports 2D layout diagnostics
/// (out-of-frame bounds and overlapping sibling objects).
pub fn inspect_scene(
    scene: &Scene,
    storyboard_out: impl AsRef<Path>,
    tile_width: u32,
    tile_height: u32,
) -> Result<InspectReport, RenderError> {
    let times = scene.segment_end_times();
    let (device, queue, _) = create_headless_device()?;
    let mut renderer = GpuRenderer::new(
        &device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        tile_width,
        tile_height,
    );

    let mut tiles = Vec::with_capacity(times.len());
    let mut issues = Vec::new();
    let is_2d = scene.camera.phi.abs() < 1e-3;
    let half_h = scene.camera.frame_height * 0.5;
    let half_w = half_h * (tile_width as f64 / tile_height.max(1) as f64);

    for &t in &times {
        let rgba = render_single_rgba(&device, &queue, &mut renderer, scene, t, tile_width, tile_height);
        tiles.push(rgba);

        if is_2d {
            let state = scene.evaluate_at(t);
            let mut boxes = Vec::new();
            for m in &state.vobjects {
                if !m.visible || m.style.fixed_in_frame {
                    continue;
                }
                let bb = m.bounding_box();
                if bb.is_empty() {
                    continue;
                }
                let label = m
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("VMobject#{}", m.id.0));
                if bb.min.x < -half_w - 0.05
                    || bb.max.x > half_w + 0.05
                    || bb.min.y < -half_h - 0.05
                    || bb.max.y > half_h + 0.05
                {
                    issues.push(LayoutIssue {
                        time: t,
                        kind: "out_of_frame".into(),
                        detail: format!(
                            "{label} exceeds frame bounds ([{:.2}..{:.2}], [{:.2}..{:.2}])",
                            bb.min.x, bb.max.x, bb.min.y, bb.max.y
                        ),
                    });
                }
                boxes.push((label, bb));
            }
            for i in 0..boxes.len() {
                for j in (i + 1)..boxes.len() {
                    let (n1, b1) = &boxes[i];
                    let (n2, b2) = &boxes[j];
                    if n1 == "axes" || n2 == "axes" || n1 == "grid" || n2 == "grid" {
                        continue;
                    }
                    let ox = (b1.max.x.min(b2.max.x) - b1.min.x.max(b2.min.x)).max(0.0);
                    let oy = (b1.max.y.min(b2.max.y) - b1.min.y.max(b2.min.y)).max(0.0);
                    let overlap_area = ox * oy;
                    if overlap_area > 0.08 {
                        issues.push(LayoutIssue {
                            time: t,
                            kind: "overlap".into(),
                            detail: format!("{n1} overlaps {n2} (area {overlap_area:.2})"),
                        });
                    }
                }
            }
        }
    }

    let cols = if tiles.len() <= 2 {
        tiles.len().max(1)
    } else if tiles.len() <= 6 {
        3
    } else {
        4
    };
    let rows = tiles.len().div_ceil(cols).max(1);
    let pad = 12u32;
    let total_w = cols as u32 * tile_width + (cols as u32 + 1) * pad;
    let total_h = rows as u32 * tile_height + (rows as u32 + 1) * pad;
    let mut canvas = vec![0u8; (total_w * total_h * 4) as usize];
    // Fill storyboard gutter background (#181C26)
    for px in canvas.chunks_exact_mut(4) {
        px[0] = 24;
        px[1] = 28;
        px[2] = 38;
        px[3] = 255;
    }

    for (idx, tile) in tiles.iter().enumerate() {
        let col = (idx % cols) as u32;
        let row = (idx / cols) as u32;
        let ox = pad + col * (tile_width + pad);
        let oy = pad + row * (tile_height + pad);
        for y in 0..tile_height {
            let src = (y * tile_width * 4) as usize;
            let dst = (((oy + y) * total_w + ox) * 4) as usize;
            let len = (tile_width * 4) as usize;
            canvas[dst..dst + len].copy_from_slice(&tile[src..src + len]);
        }
    }

    write_png_rgba(storyboard_out.as_ref(), total_w, total_h, &canvas)?;

    Ok(InspectReport {
        sampled_times: times,
        issues,
        storyboard_width: total_w,
        storyboard_height: total_h,
    })
}

/// Measures raw CPU evaluation + GPU MSAA rendering throughput without video encoding overhead.
pub fn benchmark_scene(
    scene: &Scene,
    width: u32,
    height: u32,
    frames: u32,
) -> Result<BenchmarkReport, RenderError> {
    let frames = frames.max(1);
    let (device, queue, info) = create_headless_device()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = GpuRenderer::new(&device, format, width, height);

    let target_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bench_resolve"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target_view = target_tex.create_view(&Default::default());

    let dur = scene.total_duration();
    let mut eval_total = 0.0_f64;
    let mut gpu_total = 0.0_f64;

    let warm_state = scene.evaluate_at(0.0);
    let mut warm_enc = device.create_command_encoder(&Default::default());
    renderer.render_state(&device, &queue, &mut warm_enc, &target_view, &warm_state, width, height);
    queue.submit(Some(warm_enc.finish()));
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });

    let wall_start = Instant::now();
    for i in 0..frames {
        let t = (i as f64 / frames as f64) * dur;
        let e0 = Instant::now();
        let state = scene.evaluate_at(t);
        eval_total += e0.elapsed().as_secs_f64();

        let g0 = Instant::now();
        let mut enc = device.create_command_encoder(&Default::default());
        renderer.render_state(&device, &queue, &mut enc, &target_view, &state, width, height);
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        gpu_total += g0.elapsed().as_secs_f64();
    }
    let wall_secs = wall_start.elapsed().as_secs_f64();

    Ok(BenchmarkReport {
        frames,
        width,
        height,
        wall_secs,
        avg_fps: frames as f64 / wall_secs.max(1e-6),
        avg_eval_ms: (eval_total / frames as f64) * 1000.0,
        avg_gpu_ms: (gpu_total / frames as f64) * 1000.0,
        adapter_name: info.name,
    })
}
