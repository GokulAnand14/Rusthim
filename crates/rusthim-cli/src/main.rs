mod demos;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand, ValueEnum};
use rusthim::render::{
    EncodePreset, ExportOptions, RenderQuality, VideoEncoder, benchmark_scene, export_video,
    inspect_scene, render_png, run_preview,
};
use rusthim::script::eval_script_file;

#[derive(Parser)]
#[command(
    name = "rusthim",
    about = "Real-time GPU-accelerated Manim engine in Rust (supports built-in scenes & zero-compile .rhai scripts)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Clone, Copy, ValueEnum)]
enum QualityArg {
    Low,
    Medium,
    High,
    Ultra,
}

impl From<QualityArg> for RenderQuality {
    fn from(q: QualityArg) -> Self {
        match q {
            QualityArg::Low => RenderQuality::Low,
            QualityArg::Medium => RenderQuality::Medium,
            QualityArg::High => RenderQuality::High,
            QualityArg::Ultra => RenderQuality::Ultra,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum PresetArg {
    Ultrafast,
    Superfast,
    Veryfast,
    Fast,
    Medium,
}

impl From<PresetArg> for EncodePreset {
    fn from(p: PresetArg) -> Self {
        match p {
            PresetArg::Ultrafast => EncodePreset::Ultrafast,
            PresetArg::Superfast => EncodePreset::Superfast,
            PresetArg::Veryfast => EncodePreset::Veryfast,
            PresetArg::Fast => EncodePreset::Fast,
            PresetArg::Medium => EncodePreset::Medium,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum EncoderArg {
    Auto,
    Libx264,
    Nvenc,
}

impl From<EncoderArg> for VideoEncoder {
    fn from(e: EncoderArg) -> Self {
        match e {
            EncoderArg::Auto => VideoEncoder::Auto,
            EncoderArg::Libx264 => VideoEncoder::Libx264,
            EncoderArg::Nvenc => VideoEncoder::Nvenc,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Launch the interactive real-time GPU preview window
    Preview {
        /// Scene name or path to a .rhai script
        target: Option<String>,
        #[arg(short, long, default_value = "showcase")]
        scene: String,
    },
    /// Render a scene or .rhai script headlessly to MP4 or GIF via GPU + FFmpeg
    Render {
        /// Scene name or path to a .rhai script
        target: Option<String>,
        #[arg(short, long, default_value = "showcase")]
        scene: String,
        #[arg(short, long, default_value = "output.mp4")]
        out: PathBuf,
        #[arg(short, long, value_enum, default_value_t = QualityArg::High)]
        quality: QualityArg,
        #[arg(short, long, value_enum, default_value_t = PresetArg::Fast)]
        preset: PresetArg,
        #[arg(short, long, value_enum, default_value_t = EncoderArg::Auto)]
        encoder: EncoderArg,
        #[arg(long, default_value_t = 18)]
        crf: u8,
    },
    /// Render a single frame PNG snapshot at timestamp `time`
    Snapshot {
        /// Scene name or path to a .rhai script
        target: Option<String>,
        #[arg(short, long, default_value = "showcase")]
        scene: String,
        #[arg(short, long, default_value_t = 2.0)]
        time: f64,
        #[arg(short, long, default_value = "snapshot.png")]
        out: PathBuf,
        #[arg(long, default_value_t = 1920)]
        width: u32,
        #[arg(long, default_value_t = 1080)]
        height: u32,
    },
    /// Generate a storyboard PNG and check 2D layout diagnostics
    Inspect {
        /// Scene name or path to a .rhai script
        target: Option<String>,
        #[arg(short, long, default_value = "showcase")]
        scene: String,
        #[arg(short, long, default_value = "storyboard.png")]
        out: PathBuf,
        #[arg(long, default_value_t = 640)]
        tile_width: u32,
        #[arg(long, default_value_t = 360)]
        tile_height: u32,
    },
    /// Benchmark headless CPU evaluation + GPU MSAA rendering throughput
    Bench {
        /// Scene name or path to a .rhai script
        target: Option<String>,
        #[arg(short, long, default_value = "showcase")]
        scene: String,
        #[arg(short, long, default_value_t = 300)]
        frames: u32,
        #[arg(long, default_value_t = 1920)]
        width: u32,
        #[arg(long, default_value_t = 1080)]
        height: u32,
    },
    /// List available built-in scenes
    List,
}

fn load_scene_or_exit(target: Option<&str>, fallback: &str) -> rusthim::prelude::Scene {
    let spec = target.unwrap_or(fallback);
    let p = Path::new(spec);
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("rhai")) || p.exists() {
        match eval_script_file(p) {
            Ok(s) => return s,
            Err(e) => {
                eprintln!("Script error in '{}': {e}", p.display());
                std::process::exit(1);
            }
        }
    }
    match demos::build_scene(spec) {
        Some(s) => s,
        None => {
            eprintln!(
                "Unknown scene or missing script '{spec}'. Built-in scenes: {}",
                demos::scene_names().join(", ")
            );
            std::process::exit(1);
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let cmd = cli.command.unwrap_or(Commands::Preview {
        target: None,
        scene: "showcase".to_string(),
    });

    match cmd {
        Commands::List => {
            println!("Available built-in scenes (or pass any .rhai script path):");
            for name in demos::scene_names() {
                println!("  - {name}");
            }
        }
        Commands::Preview { target, scene } => {
            let s = load_scene_or_exit(target.as_deref(), &scene);
            if let Err(e) = run_preview(s) {
                eprintln!("Preview error: {e}");
                std::process::exit(1);
            }
        }
        Commands::Render {
            target,
            scene,
            out,
            quality,
            preset,
            encoder,
            crf,
        } => {
            let s = load_scene_or_exit(target.as_deref(), &scene);
            println!("Rendering '{}' to {}...", s.name, out.display());
            let opts = ExportOptions {
                quality: quality.into(),
                preset: preset.into(),
                encoder: encoder.into(),
                crf,
                show_progress: true,
            };
            match export_video(&s, &out, opts) {
                Ok(r) => {
                    println!(
                        "Done! {} frames ({:.2}s @ {}x{} {}fps) in {:.2}s ({:.1} render fps) [{} / {}]",
                        r.total_frames,
                        r.duration_secs,
                        r.width,
                        r.height,
                        r.target_fps,
                        r.wall_secs,
                        r.effective_fps,
                        r.adapter_name,
                        r.encoder_used
                    );
                }
                Err(e) => {
                    eprintln!("Render failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Snapshot {
            target,
            scene,
            time,
            out,
            width,
            height,
        } => {
            let s = load_scene_or_exit(target.as_deref(), &scene);
            if let Err(e) = render_png(&s, time, &out, width, height) {
                eprintln!("Snapshot failed: {e}");
                std::process::exit(1);
            }
            println!(
                "Saved {}x{} snapshot of '{}' @ t={:.2}s to {}",
                width,
                height,
                s.name,
                time,
                out.display()
            );
        }
        Commands::Inspect {
            target,
            scene,
            out,
            tile_width,
            tile_height,
        } => {
            let s = load_scene_or_exit(target.as_deref(), &scene);
            match inspect_scene(&s, &out, tile_width, tile_height) {
                Ok(rep) => {
                    println!(
                        "Storyboard ({}x{}, {} panels) written to {}",
                        rep.storyboard_width,
                        rep.storyboard_height,
                        rep.sampled_times.len(),
                        out.display()
                    );
                    if rep.issues.is_empty() {
                        println!("Layout check: 0 issues detected.");
                    } else {
                        println!("Layout check: {} issue(s):", rep.issues.len());
                        for iss in &rep.issues {
                            println!("  [t={:.2}s] {}: {}", iss.time, iss.kind, iss.detail);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Inspect failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Bench {
            target,
            scene,
            frames,
            width,
            height,
        } => {
            let s = load_scene_or_exit(target.as_deref(), &scene);
            println!(
                "Benchmarking '{}' ({} frames @ {}x{})...",
                s.name, frames, width, height
            );
            match benchmark_scene(&s, width, height, frames) {
                Ok(b) => {
                    println!(
                        "Adapter: {}\nFrames: {} in {:.3}s => {:.1} FPS\nAvg scene eval: {:.3} ms | Avg GPU render+submit: {:.3} ms",
                        b.adapter_name, b.frames, b.wall_secs, b.avg_fps, b.avg_eval_ms, b.avg_gpu_ms
                    );
                }
                Err(e) => {
                    eprintln!("Benchmark failed: {e}");
                    std::process::exit(1);
                }
            }
        }
    }
}
