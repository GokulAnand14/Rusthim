//! SVG parsing (`SVGMobject`), TrueType/OpenType typography (`Text`), and cached LaTeX (`MathTex` / `Tex`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use glam::DVec3;
use rusthim_core::{Color, PathBuilder, VGroup, VMobject, WHITE};
use sha2::{Digest, Sha256};
use thiserror::Error;
use ttf_parser::{Face, GlyphId, OutlineBuilder};
use usvg::tiny_skia_path::PathSegment;

#[derive(Debug, Error)]
pub enum TextError {
    #[error("SVG parse error: {0}")]
    SvgParse(#[from] usvg::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("no suitable system font found for '{0}'")]
    FontNotFound(String),
    #[error("failed to parse font '{0}': {1}")]
    FontParse(String, String),
    #[error("LaTeX tool '{0}' failed (exit {1:?}): {2}")]
    LatexFailed(String, Option<i32>, String),
    #[error("required LaTeX binary '{0}' not found in PATH")]
    MissingBinary(String),
}

// ============================================================================
// SVG -> VMobject
// ============================================================================

pub struct SVGMobject;

impl SVGMobject {
    pub fn from_file(path: impl AsRef<Path>) -> Result<VMobject, TextError> {
        let bytes = std::fs::read(path)?;
        Self::from_bytes(&bytes)
    }

    pub fn from_str(svg: &str) -> Result<VMobject, TextError> {
        Self::from_bytes(svg.as_bytes())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<VMobject, TextError> {
        let opt = usvg::Options::default();
        let resolvers = usvg::Resolvers::default();
        let tree = usvg::Tree::from_data(bytes, &opt, &resolvers)?;
        let mut children = Vec::new();
        collect_usvg_group(tree.root(), &mut children);
        let mut group = VGroup::group(children);
        group.center();
        Ok(group)
    }
}

fn usvg_color(paint: &usvg::Paint, opacity: usvg::Opacity) -> Option<Color> {
    match paint {
        usvg::Paint::Color(c) => Some(Color::from_rgba8(
            c.red,
            c.green,
            c.blue,
            (opacity.get() * 255.0).round() as u8,
        )),
        _ => Some(WHITE.with_alpha(opacity.get())),
    }
}

fn collect_usvg_group(group: &usvg::Group, out: &mut Vec<VMobject>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => {
                collect_usvg_group(g, out);
            }
            usvg::Node::Path(p) => {
                if !p.is_visible() {
                    continue;
                }
                let abs_t = p.abs_transform();
                let to_world = |x: f32, y: f32| -> DVec3 {
                    let tx = abs_t.sx * x + abs_t.kx * y + abs_t.tx;
                    let ty = abs_t.ky * x + abs_t.sy * y + abs_t.ty;
                    // Flip SVG +Y down -> Manim +Y up, scaled nicely to world units (~100px = 1 unit).
                    DVec3::new(tx as f64 * 0.02, -ty as f64 * 0.02, 0.0)
                };

                let mut pb = PathBuilder::new();
                for seg in p.data().segments() {
                    match seg {
                        PathSegment::MoveTo(pt) => {
                            pb.move_to(to_world(pt.x, pt.y));
                        }
                        PathSegment::LineTo(pt) => {
                            pb.line_to(to_world(pt.x, pt.y));
                        }
                        PathSegment::QuadTo(q1, pt) => {
                            pb.quad_to(to_world(q1.x, q1.y), to_world(pt.x, pt.y));
                        }
                        PathSegment::CubicTo(c1, c2, pt) => {
                            pb.cubic_to(
                                to_world(c1.x, c1.y),
                                to_world(c2.x, c2.y),
                                to_world(pt.x, pt.y),
                            );
                        }
                        PathSegment::Close => {
                            pb.close();
                        }
                    }
                }
                let path = pb.build();
                if path.is_empty() {
                    continue;
                }
                let mut mob = VMobject::from_path(path);
                if let Some(fill) = p.fill() {
                    if let Some(c) = usvg_color(fill.paint(), fill.opacity()) {
                        mob.style.fill_color = c;
                        mob.style.fill_opacity = c.a;
                    }
                } else {
                    mob.style.fill_opacity = 0.0;
                }
                if let Some(stroke) = p.stroke() {
                    if let Some(c) = usvg_color(stroke.paint(), stroke.opacity()) {
                        mob.style.stroke_color = c;
                        mob.style.stroke_opacity = c.a;
                        mob.style.stroke_width = (stroke.width().get() * 1.2).max(0.5);
                    }
                } else {
                    mob.style.stroke_opacity = 0.0;
                    mob.style.stroke_width = 0.0;
                }
                out.push(mob);
            }
            usvg::Node::Text(t) => {
                collect_usvg_group(t.flattened(), out);
            }
            usvg::Node::Image(_) => {}
        }
    }
}

// ============================================================================
// Font Database + TrueType/OpenType Text -> VMobject
// ============================================================================

fn global_fontdb() -> &'static Mutex<fontdb::Database> {
    static DB: OnceLock<Mutex<fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        Mutex::new(db)
    })
}

struct TtfOutlineAdapter {
    pb: PathBuilder,
    origin: DVec3,
    scale: f64,
}

impl OutlineBuilder for TtfOutlineAdapter {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb
            .move_to(self.origin + DVec3::new(x as f64 * self.scale, y as f64 * self.scale, 0.0));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.pb
            .line_to(self.origin + DVec3::new(x as f64 * self.scale, y as f64 * self.scale, 0.0));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.pb.quad_to(
            self.origin + DVec3::new(x1 as f64 * self.scale, y1 as f64 * self.scale, 0.0),
            self.origin + DVec3::new(x as f64 * self.scale, y as f64 * self.scale, 0.0),
        );
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.pb.cubic_to(
            self.origin + DVec3::new(x1 as f64 * self.scale, y1 as f64 * self.scale, 0.0),
            self.origin + DVec3::new(x2 as f64 * self.scale, y2 as f64 * self.scale, 0.0),
            self.origin + DVec3::new(x as f64 * self.scale, y as f64 * self.scale, 0.0),
        );
    }
    fn close(&mut self) {
        self.pb.close();
    }
}

#[derive(Debug, Clone)]
pub struct TextStyle {
    pub font_family: String,
    pub font_size: f64,
    pub color: Color,
    pub line_spacing: f64,
    pub stroke_width: f32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_family: "Segoe UI".to_string(),
            font_size: 48.0,
            color: WHITE,
            line_spacing: 1.25,
            stroke_width: 0.0,
        }
    }
}

pub struct Text;

impl Text {
    /// Creates vector glyph `VMobject`s using the default system font.
    /// In Manim, `font_size = 48.0` corresponds to ~`0.6` world units cap height.
    pub fn new(content: &str) -> VMobject {
        Self::styled(content, TextStyle::default())
            .unwrap_or_else(|_| Self::fallback_vector_text(content, 48.0, WHITE))
    }

    pub fn with_size(content: &str, font_size: f64) -> VMobject {
        Self::styled(
            content,
            TextStyle {
                font_size,
                ..Default::default()
            },
        )
        .unwrap_or_else(|_| Self::fallback_vector_text(content, font_size, WHITE))
    }

    pub fn styled(content: &str, style: TextStyle) -> Result<VMobject, TextError> {
        let db = global_fontdb().lock().unwrap();
        let candidates = [
            style.font_family.as_str(),
            "Segoe UI",
            "Arial",
            "Liberation Sans",
            "DejaVu Sans",
            "Consolas",
        ];
        let mut font_id = None;
        for name in candidates {
            let q = fontdb::Query {
                families: &[fontdb::Family::Name(name)],
                ..Default::default()
            };
            if let Some(id) = db.query(&q) {
                font_id = Some(id);
                break;
            }
        }
        if font_id.is_none() {
            font_id = db.query(&fontdb::Query {
                families: &[fontdb::Family::SansSerif],
                ..Default::default()
            });
        }
        let font_id = font_id.ok_or_else(|| TextError::FontNotFound(style.font_family.clone()))?;

        let result = db.with_face_data(font_id, |data, face_index| {
            Self::layout_with_font_data(content, &style, data, face_index)
        });
        match result {
            Some(Ok(mob)) => Ok(mob),
            Some(Err(e)) => Err(e),
            None => Err(TextError::FontNotFound(style.font_family)),
        }
    }

    fn layout_with_font_data(
        content: &str,
        style: &TextStyle,
        data: &[u8],
        face_index: u32,
    ) -> Result<VMobject, TextError> {
        let face = Face::parse(data, face_index)
            .map_err(|e| TextError::FontParse(style.font_family.clone(), e.to_string()))?;

        let units_per_em = face.units_per_em() as f64;
        // 48 pt -> ~0.65 world units em-height (ManimCE calibrated scale)
        let world_em = style.font_size * (0.65 / 48.0);
        let scale = world_em / units_per_em;
        let line_advance = world_em * style.line_spacing;

        let mut glyph_mobs = Vec::new();
        let mut cursor_y = 0.0_f64;

        for line in content.lines() {
            let mut cursor_x = 0.0_f64;
            let mut prev_glyph: Option<GlyphId> = None;
            for ch in line.chars() {
                let gid = face.glyph_index(ch).unwrap_or(GlyphId(0));
                if let Some(prev) = prev_glyph {
                    if let Some(kern_table) = face.tables().kern {
                        for sub in kern_table.subtables {
                            if let Some(k) = sub.glyphs_kerning(prev, gid) {
                                cursor_x += k as f64 * scale;
                            }
                        }
                    }
                }

                let mut adapter = TtfOutlineAdapter {
                    pb: PathBuilder::new(),
                    origin: DVec3::new(cursor_x, cursor_y, 0.0),
                    scale,
                };
                if face.outline_glyph(gid, &mut adapter).is_some() {
                    let path = adapter.pb.build();
                    if !path.is_empty() {
                        let mut gm = VMobject::from_path(path).with_fill(style.color, 1.0);
                        if style.stroke_width > 0.0 {
                            gm.set_stroke(style.color, style.stroke_width, 1.0);
                        } else {
                            gm.set_stroke(style.color, 0.0, 0.0);
                        }
                        glyph_mobs.push(gm);
                    }
                }

                let adv = face.glyph_hor_advance(gid).unwrap_or((units_per_em * 0.5) as u16) as f64;
                cursor_x += adv * scale;
                prev_glyph = Some(gid);
            }
            cursor_y -= line_advance;
        }

        if content.is_empty() {
            return Ok(VMobject::new());
        }
        let mut group = VGroup::group(glyph_mobs);
        group.center();
        Ok(group)
    }

    /// Minimal geometric fallback if no OS fonts exist in a container.
    fn fallback_vector_text(content: &str, font_size: f64, color: Color) -> VMobject {
        let h = font_size * (0.45 / 48.0);
        let w = h * 0.55;
        let mut chars = Vec::new();
        for (i, ch) in content.chars().enumerate() {
            if ch.is_whitespace() {
                continue;
            }
            let x = i as f64 * (w * 1.35);
            let mut pb = PathBuilder::new();
            pb.move_to(DVec3::new(x, 0.0, 0.0))
                .line_to(DVec3::new(x + w, 0.0, 0.0))
                .line_to(DVec3::new(x + w, h, 0.0))
                .line_to(DVec3::new(x, h, 0.0))
                .close();
            chars.push(VMobject::from_path(pb.build()).with_stroke(color, 2.5, 1.0));
        }
        let mut g = VGroup::group(chars);
        g.center();
        g
    }
}

// ============================================================================
// LaTeX -> DVI -> dvisvgm -> SVGMobject (with SHA-256 disk + memory cache)
// ============================================================================

fn tex_memory_cache() -> &'static Mutex<HashMap<String, VMobject>> {
    static CACHE: OnceLock<Mutex<HashMap<String, VMobject>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct MathTex;

impl MathTex {
    /// Compiles a math-mode LaTeX expression (automatically wrapped in `\[ ... \]`) using `latex` + `dvisvgm`,
    /// caching the resulting SVG under `.rusthim_cache/tex/`.
    pub fn new(latex_expr: &str) -> Result<VMobject, TextError> {
        let wrapped = format!(r"\[\displaystyle {latex_expr}\]");
        Tex::render_document(&wrapped, true)
    }

    /// Convenience constructor that falls back to `Text` with a stderr warning if LaTeX is unavailable.
    pub fn new_or_fallback(latex_expr: &str) -> VMobject {
        match Self::new(latex_expr) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("[rusthim-text] MathTex fallback for '{latex_expr}': {e}");
                Text::new(latex_expr)
            }
        }
    }
}

pub struct Tex;

impl Tex {
    pub fn new(tex_body: &str) -> Result<VMobject, TextError> {
        Self::render_document(tex_body, false)
    }

    fn render_document(body: &str, math_mode: bool) -> Result<VMobject, TextError> {
        let tex_src = format!(
            concat!(
                "\\documentclass[preview]{{standalone}}\n",
                "\\usepackage{{amsmath,amssymb,amsfonts}}\n",
                "\\begin{{document}}\n",
                "{}\n",
                "\\end{{document}}\n"
            ),
            body
        );
        let _ = math_mode;

        let mut hasher = Sha256::new();
        hasher.update(tex_src.as_bytes());
        let key = format!("{:x}", hasher.finalize());

        if let Some(cached) = tex_memory_cache().lock().unwrap().get(&key) {
            return Ok(cached.duplicate());
        }

        let cache_dir = PathBuf::from(".rusthim_cache").join("tex");
        let svg_path = cache_dir.join(format!("{key}.svg"));

        let svg_bytes = if svg_path.exists() {
            std::fs::read(&svg_path)?
        } else {
            std::fs::create_dir_all(&cache_dir)?;
            let work_dir = cache_dir.join(format!("tmp_{key}"));
            std::fs::create_dir_all(&work_dir)?;
            let tex_file = work_dir.join("expr.tex");
            std::fs::write(&tex_file, &tex_src)?;

            let latex_out = Command::new("latex")
                .arg("-interaction=nonstopmode")
                .arg("-halt-on-error")
                .arg("expr.tex")
                .current_dir(&work_dir)
                .output()
                .map_err(|e| {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        TextError::MissingBinary("latex".into())
                    } else {
                        TextError::Io(e)
                    }
                })?;

            if !latex_out.status.success() {
                let log = String::from_utf8_lossy(&latex_out.stdout).to_string()
                    + &String::from_utf8_lossy(&latex_out.stderr);
                let _ = std::fs::remove_dir_all(&work_dir);
                return Err(TextError::LatexFailed(
                    "latex".into(),
                    latex_out.status.code(),
                    log,
                ));
            }

            let dvi_out = Command::new("dvisvgm")
                .arg("--no-fonts")
                .arg("--exact-bbox")
                .arg("-o")
                .arg("expr.svg")
                .arg("expr.dvi")
                .current_dir(&work_dir)
                .output()
                .map_err(|e| {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        TextError::MissingBinary("dvisvgm".into())
                    } else {
                        TextError::Io(e)
                    }
                })?;

            if !dvi_out.status.success() {
                let log = String::from_utf8_lossy(&dvi_out.stderr).to_string();
                let _ = std::fs::remove_dir_all(&work_dir);
                return Err(TextError::LatexFailed(
                    "dvisvgm".into(),
                    dvi_out.status.code(),
                    log,
                ));
            }

            let bytes = std::fs::read(work_dir.join("expr.svg"))?;
            std::fs::write(&svg_path, &bytes)?;
            let _ = std::fs::remove_dir_all(&work_dir);
            bytes
        };

        let mut mob = SVGMobject::from_bytes(&svg_bytes)?;
        // dvisvgm standalone SVG at 10pt -> scale so standard Manim MathTex height (~0.7-1.0 units) matches `Text`
        mob.scale(2.8);
        mob.center();
        mob.set_fill(WHITE, 1.0);
        mob.set_stroke(WHITE, 0.0, 0.0);
        tex_memory_cache().lock().unwrap().insert(key, mob.clone());
        Ok(mob)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_renders_non_empty_paths() {
        let t = Text::new("Rusthim");
        assert!(!t.submobjects.is_empty());
        assert!(t.get_width() > 0.1);
        assert!(t.get_height() > 0.1);
    }

    #[test]
    fn svg_parses_path() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
            <path d="M 10 10 L 90 10 L 50 90 Z" fill="#58C4DD"/>
        </svg>"##;
        let m = SVGMobject::from_str(svg).unwrap();
        assert_eq!(m.submobjects.len(), 1);
        assert!(m.get_width() > 0.5);
    }
}
