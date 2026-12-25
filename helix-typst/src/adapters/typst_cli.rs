//! Typst CLI implementation of the compilation port.
//!
//! It owns settings, font extraction, emitting planned Typst source, process
//! invocation, temporary files, and CLI diagnostics. SVG processing belongs to
//! the SVG adapter.

use std::path::{Path, PathBuf};

use typst_syntax::{ast::AstNode, SyntaxKind};

use crate::{
    core::{CompilationPlan, ConstructRule, PageFill, PageWidth, Planner, PlannerSettings},
    ports::{CompileRequest, TypstRenderer, TypstSettings},
};

/// Extra room below the content box: Typst's auto page height omits the last
/// line's descent, so a 1pt page margin clips wrapped caption descenders.
const BOTTOM_PADDING_PT: f32 = 3.0;

/// Gulix bundles Inter Math for equations and IBM Plex Mono for text in
/// tables and captions. Both families are OFL-licensed.
pub const BUNDLED_FONTS: &[(&str, &[u8])] = &[
    (
        "InterMath-Regular.ttf",
        include_bytes!("../../assets/fonts/InterMath-Regular.ttf"),
    ),
    (
        "InterMath-Bold.ttf",
        include_bytes!("../../assets/fonts/InterMath-Bold.ttf"),
    ),
    (
        "IBMPlexMono-Regular.ttf",
        include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf"),
    ),
    (
        "IBMPlexMono-Bold.ttf",
        include_bytes!("../../assets/fonts/IBMPlexMono-Bold.ttf"),
    ),
    (
        "IBMPlexMono-Italic.ttf",
        include_bytes!("../../assets/fonts/IBMPlexMono-Italic.ttf"),
    ),
    (
        "IBMPlexMono-BoldItalic.ttf",
        include_bytes!("../../assets/fonts/IBMPlexMono-BoldItalic.ttf"),
    ),
];

pub const DEFAULT_SETTINGS: TypstSettings<'static> = TypstSettings {
    fonts: BUNDLED_FONTS,
    math_font: "Inter Math",
    body_font: "IBM Plex Mono",
    math_font_scale: 1.0,
    construct_rules: true,
    inline_margin_pt: 0.0,
    block_margin_pt: 1.0,
};

#[derive(Clone)]
pub struct TypstCliRenderer {
    executable: PathBuf,
    font_dir: Option<PathBuf>,
    math_font: String,
    body_font: String,
    math_font_scale: f32,
    construct_rules: bool,
    inline_margin_pt: f32,
    block_margin_pt: f32,
}

impl TypstCliRenderer {
    pub fn new(executable: PathBuf) -> Self {
        Self {
            executable,
            font_dir: None,
            math_font: DEFAULT_SETTINGS.math_font.into(),
            body_font: DEFAULT_SETTINGS.body_font.into(),
            math_font_scale: DEFAULT_SETTINGS.math_font_scale,
            construct_rules: DEFAULT_SETTINGS.construct_rules,
            inline_margin_pt: DEFAULT_SETTINGS.inline_margin_pt,
            block_margin_pt: DEFAULT_SETTINGS.block_margin_pt,
        }
    }

    fn planner_settings(&self) -> PlannerSettings<'_> {
        PlannerSettings {
            math_font: &self.math_font,
            body_font: &self.body_font,
            math_font_scale: self.math_font_scale,
            construct_rules: self.construct_rules,
            inline_margin_pt: self.inline_margin_pt,
            block_margin_pt: self.block_margin_pt,
        }
    }
}

#[derive(Debug)]
pub enum TypstCliError {
    SettingsNotLoaded,
    Spawn(std::io::Error),
    Io(std::io::Error),
    Compile { stderr: String },
    InvalidSvg(String),
}

impl TypstRenderer for TypstCliRenderer {
    type Error = TypstCliError;

    fn load_settings(&mut self, settings: TypstSettings) -> Result<(), Self::Error> {
        let mut seed: u64 = 0xcbf_29ce_4842_2325;
        for (_, file) in settings.fonts {
            for byte in *file {
                seed ^= u64::from(*byte);
                seed = seed.wrapping_mul(0x100_0000_01b3);
            }
        }

        let dir = std::env::temp_dir().join(format!("gulix-fonts-{seed:016x}"));
        std::fs::create_dir_all(&dir).map_err(TypstCliError::Io)?;
        for (name, bytes) in settings.fonts {
            let target = dir.join(name);
            if !target.exists() {
                let staging = dir.join(format!(".{name}.staging"));
                std::fs::write(&staging, bytes).map_err(TypstCliError::Io)?;
                std::fs::rename(&staging, &target).map_err(TypstCliError::Io)?;
            }
        }

        self.font_dir = Some(dir);
        self.math_font = settings.math_font.into();
        self.body_font = settings.body_font.into();
        self.math_font_scale = settings.math_font_scale;
        self.construct_rules = settings.construct_rules;
        self.inline_margin_pt = settings.inline_margin_pt;
        self.block_margin_pt = settings.block_margin_pt;
        Ok(())
    }

    fn render(&self, request: &CompileRequest) -> Result<String, Self::Error> {
        let font_dir = self
            .font_dir
            .as_ref()
            .ok_or(TypstCliError::SettingsNotLoaded)?;
        let context = request.context;
        let settings = self.planner_settings();
        let plan = Planner::new(context, settings).plan(request.kind, &request.requirements);
        let source = assemble_source(&plan, request.preamble, request.source);

        let root = &context.source_root;
        let compile_root = compile_root(root, request.preamble);

        let input = tempfile::Builder::new()
            .prefix(".gulix-")
            .suffix(".typ")
            .tempfile_in(root)
            .map_err(TypstCliError::Io)?;

        let output = tempfile::Builder::new()
            .prefix(".gulix-")
            .suffix(".svg")
            .tempfile_in(root)
            .map_err(TypstCliError::Io)?;

        std::fs::write(input.path(), source.as_bytes()).map_err(TypstCliError::Io)?;

        let result = std::process::Command::new(&self.executable)
            .arg("compile")
            .arg("--format")
            .arg("svg")
            .arg("--font-path")
            .arg(font_dir)
            .arg("--root")
            .arg(&compile_root)
            .arg(input.path())
            .arg(output.path())
            .output()
            .map_err(TypstCliError::Spawn)?;
        if !result.status.success() {
            return Err(TypstCliError::Compile {
                stderr: String::from_utf8_lossy(&result.stderr).trim().to_owned(),
            });
        }

        let svg = std::fs::read(output.path()).map_err(TypstCliError::Io)?;
        String::from_utf8(svg).map_err(|error| TypstCliError::InvalidSvg(error.to_string()))
    }
}

// Helix/Tinymist presents source diagnostics; this adapter creates no preview-specific UI.

fn compile_root(source_root: &Path, preamble: &str) -> PathBuf {
    let Ok(root) = std::fs::canonicalize(source_root) else {
        return source_root.to_path_buf();
    };
    if preamble.is_empty() {
        return root;
    }

    let mut common = root.clone();
    let tree = typst_syntax::parse(preamble);
    for node in tree.children() {
        if node.kind() != SyntaxKind::ModuleImport {
            continue;
        }
        let Some(import) = typst_syntax::ast::ModuleImport::from_untyped(node) else {
            continue;
        };
        let typst_syntax::ast::Expr::Str(path) = import.source() else {
            continue;
        };
        let path = path.get();
        let path: &str = &path;
        if path.starts_with('@') || path.starts_with('/') {
            continue;
        }
        let Ok(target) = std::fs::canonicalize(root.join(path)) else {
            continue;
        };
        let mut ancestor = PathBuf::new();
        for (left, right) in common.components().zip(target.components()) {
            if left != right {
                break;
            }
            ancestor.push(left.as_os_str());
        }
        common = ancestor;
    }

    common
}

fn assemble_source(plan: &CompilationPlan<'_>, preamble: &str, fragment: &str) -> String {
    let foreground = rgba_percent(plan.foreground_rgba);
    let page_fill = match plan.page_fill {
        PageFill::Transparent => "none",
    };
    let page_width = match plan.page_width {
        PageWidth::Auto => "auto".to_owned(),
        PageWidth::Points(points) => format!("{points:.2}pt"),
    };
    let rules = match plan.construct {
        ConstructRule::None => String::new(),
        ConstructRule::MathFont(font) => {
            format!("#show math.equation: set text(font: \"{font}\")\n")
        }
        ConstructRule::TableStroke(stroke) => {
            format!("#set table(stroke: {})\n", rgba_percent(stroke))
        }
    };

    let margin_top = plan.margin_pt;
    let margin_bottom = plan.margin_pt + BOTTOM_PADDING_PT;
    format!(
        "#set page(width: {page_width}, height: auto, margin: (top: {margin_top}pt, bottom: {margin_bottom}pt, left: {margin_top}pt, right: {margin_top}pt), fill: {page_fill})\n#set text(font: \"{}\", size: {}pt, fill: {foreground})\n{rules}{preamble}{fragment}\n",
        plan.body_font, plan.font_size_pt
    )
}

fn rgba_percent(rgba: [f32; 4]) -> String {
    format!(
        "rgb({}%, {}%, {}%, {}%)",
        rgba[0] * 100.0,
        rgba[1] * 100.0,
        rgba[2] * 100.0,
        rgba[3] * 100.0,
    )
}
