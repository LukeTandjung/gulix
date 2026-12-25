use std::{path::PathBuf, sync::Arc};

use helix_core::Rope;
use helix_typst::{
    CanvasFit, CompilationRequirements, CompileRequest, DocumentPreview, FragmentId, FragmentKind,
    RenderContext, RenderRequest, RenderedFragment, SvgProcessRequest, SvgProcessor, TypstCliError,
    TypstCliRenderer, TypstRenderer, TypstSettings, UsvgProcessor, DEFAULT_SETTINGS,
};
use quickcheck::{quickcheck, QuickCheck, TestResult};

fn renderer() -> TypstCliRenderer {
    let mut renderer = TypstCliRenderer::new(PathBuf::from("typst"));
    renderer
        .load_settings(DEFAULT_SETTINGS)
        .expect("bundled fonts");
    renderer
}

fn assert_contract(rendered: &RenderedFragment) {
    let root = xmltree::Element::parse(rendered.svg.as_bytes()).expect("well-formed SVG");
    assert_eq!(root.name, "svg");
    let width: f32 = root
        .attributes
        .get("width")
        .expect("width attribute")
        .parse()
        .expect("numeric width");
    let height: f32 = root
        .attributes
        .get("height")
        .expect("height attribute")
        .parse()
        .expect("numeric height");
    assert!(width.is_finite() && width > 0.0);
    assert!(height.is_finite() && height > 0.0);
    assert_eq!(rendered.intrinsic_width_px, width);
    assert_eq!(rendered.intrinsic_height_px, height);
}

fn request(
    source: &str,
    source_root: PathBuf,
    canvas_fit: CanvasFit,
    kind: FragmentKind,
) -> RenderRequest {
    RenderRequest {
        id: FragmentId(0),
        kind,
        source: source.into(),
        preamble: String::new(),
        canvas_fit,
        context: Arc::new(RenderContext {
            body_font_size_px: 16.0,
            foreground_rgba: [0.0, 0.0, 0.0, 1.0],
            background_rgba: [1.0, 1.0, 1.0, 1.0],
            dark: false,
            available_width_px: 640.0,
            source_root,
        }),
        requirements: CompilationRequirements::natural(),
    }
}

fn measure(renderer: &TypstCliRenderer, request: &RenderRequest) -> RenderedFragment {
    let raw = renderer
        .render(&CompileRequest {
            kind: request.kind,
            source: &request.source,
            preamble: &request.preamble,
            context: &request.context,
            requirements: request.requirements,
        })
        .expect("Typst compilation");
    let svg = UsvgProcessor::new();
    svg.process(
        raw.as_bytes(),
        &SvgProcessRequest {
            source_root: &request.context.source_root,
            dark: request.context.dark,
            foreground_rgba: request.context.foreground_rgba,
            canvas_fit: request.canvas_fit,
        },
    )
    .expect("processed SVG")
}

fn relative_width_render_uses_available_measure(percent: u8) -> TestResult {
    let root = tempfile::tempdir().expect("temporary document root");
    std::fs::write(
        root.path().join("figure.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"40\"><rect width=\"64\" height=\"40\"/></svg>",
    )
    .expect("local figure");
    let width = 50 + percent % 50;
    let source = format!("#figure(image(\"figure.svg\", width: {width}%), caption: [Plot])");
    let context = RenderContext {
        body_font_size_px: 16.0,
        foreground_rgba: [0.0, 0.0, 0.0, 1.0],
        background_rgba: [1.0, 1.0, 1.0, 1.0],
        dark: false,
        available_width_px: 640.0,
        source_root: root.path().to_path_buf(),
    };
    let mut document =
        DocumentPreview::new(Rope::from(source), context.clone()).expect("relative-width figure");
    let request = document
        .requests(context)
        .into_iter()
        .next()
        .expect("render request");
    let rendered = request
        .render(&renderer(), &UsvgProcessor::new())
        .expect("relative-width render");

    assert_contract(&rendered);
    TestResult::from_bool(rendered.intrinsic_width_px > 128.0)
}

#[test]
fn relative_width_fragments_render_at_available_measure() {
    QuickCheck::new()
        .tests(8)
        .quickcheck(relative_width_render_uses_available_measure as fn(u8) -> TestResult);
}

fn fractional_table_column_render_uses_available_measure(extra: u8) -> TestResult {
    let root = tempfile::tempdir().expect("temporary document root");
    let available_width = 320.0 + f32::from(extra % 8) * 80.0;
    let context = RenderContext {
        body_font_size_px: 16.0,
        foreground_rgba: [0.0, 0.0, 0.0, 1.0],
        background_rgba: [1.0, 1.0, 1.0, 1.0],
        dark: false,
        available_width_px: available_width,
        source_root: root.path().to_path_buf(),
    };
    let source = "#table(columns: (auto, 1fr), [Name], [Value])";
    let mut document =
        DocumentPreview::new(Rope::from(source), context.clone()).expect("table document");
    let request = document
        .requests(context)
        .into_iter()
        .next()
        .expect("render request");
    let rendered = request
        .render(&renderer(), &UsvgProcessor::new())
        .expect("table render");

    assert_contract(&rendered);
    TestResult::from_bool((rendered.intrinsic_width_px - available_width).abs() <= 1.0)
}

#[test]
fn fractional_table_columns_render_at_available_measure() {
    QuickCheck::new()
        .tests(4)
        .quickcheck(fractional_table_column_render_uses_available_measure as fn(u8) -> TestResult);
}

fn imported_diagram_renders_at_available_measure(width: u8) -> TestResult {
    let root = tempfile::tempdir().expect("temporary project root");
    let document_root = root.path().join("document");
    let shared_root = root.path().join("shared");
    std::fs::create_dir_all(&document_root).expect("document directory");
    std::fs::create_dir_all(&shared_root).expect("shared directory");
    std::fs::write(
        shared_root.join("diagrams.typ"),
        "#let diagram-frame() = block(width: 100%, rect(width: 100%, height: 24pt, stroke: 1pt))\n",
    )
    .expect("shared diagram module");
    let source = "#import \"../shared/diagrams.typ\": *\n#show: missing-document-rule\n#figure(kind: image, diagram-frame(), caption: [Diagram])";
    let available_width = 320.0 + f32::from(width % 8) * 80.0;
    let context = RenderContext {
        body_font_size_px: 16.0,
        foreground_rgba: [0.0, 0.0, 0.0, 1.0],
        background_rgba: [1.0, 1.0, 1.0, 1.0],
        dark: false,
        available_width_px: available_width,
        source_root: document_root,
    };
    let mut document =
        DocumentPreview::new(Rope::from(source), context.clone()).expect("diagram document");
    let request = document
        .requests(context)
        .into_iter()
        .next()
        .expect("diagram render request");
    let rendered = request
        .render(&renderer(), &UsvgProcessor::new())
        .expect("imported diagram render");

    assert_contract(&rendered);
    TestResult::from_bool((rendered.intrinsic_width_px - available_width).abs() <= 1.0)
}

#[test]
fn imported_diagram_fragments_render_at_available_measure() {
    QuickCheck::new()
        .tests(4)
        .quickcheck(imported_diagram_renders_at_available_measure as fn(u8) -> TestResult);
}

fn ascii_text(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    bytes
        .iter()
        .map(|byte| ALPHABET[*byte as usize % ALPHABET.len()] as char)
        .collect()
}

quickcheck! {
    fn supported_constructs_render_across_varied_contexts(
        kind: u8,
        font_size: u8,
        width: u16,
        colour: u8,
        body: u8
    ) -> TestResult {
        let root = tempfile::tempdir().expect("temporary document root");
        std::fs::write(
            root.path().join("figure.svg"),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"40\"><rect width=\"64\" height=\"40\"/></svg>",
        )
        .expect("local figure");
        let source = match kind % 5 {
            0 => "$x^2$".to_owned(),
            1 => "$ sum_(i=0)^n i $".to_owned(),
            2 => format!("#table(columns: {}, [Name], [Value])", 1 + body % 4),
            3 => "#image(\"figure.svg\")".to_owned(),
            _ => "#figure(image(\"figure.svg\"), caption: [Plot])".to_owned(),
        };
        let channel = f32::from(colour) / 255.0;
        let context = RenderContext {
            body_font_size_px: 8.0 + f32::from(font_size % 25),
            foreground_rgba: [channel, 1.0 - channel, channel, 1.0],
            background_rgba: [1.0, 1.0, 1.0, 1.0],
            dark: false,
            available_width_px: 160.0 + f32::from(width % 881),
            source_root: root.path().to_path_buf(),
        };
        let mut document = DocumentPreview::new(Rope::from(source), context.clone())
            .expect("supported construct must form a document");
        let request = document
            .requests(context)
            .into_iter()
            .next()
            .expect("render request");
        let rendered = request.render(&renderer(), &UsvgProcessor::new()).expect("supported render");

        assert_contract(&rendered);
        TestResult::passed()
    }

    fn malformed_typst_always_returns_compile_failure(whitespace: u8, text: Vec<u8>) -> TestResult {
        let root = tempfile::tempdir().expect("temporary document root");
        let source = format!("#let [{}{}", " ".repeat(whitespace as usize), ascii_text(&text));
        let context = RenderContext {
            body_font_size_px: 16.0,
            foreground_rgba: [0.0, 0.0, 0.0, 1.0],
            background_rgba: [1.0, 1.0, 1.0, 1.0],
            dark: false,
            available_width_px: 640.0,
            source_root: root.path().to_path_buf(),
        };
        let result = renderer().render(&CompileRequest {
            kind: FragmentKind::InlineMath,
            source: &source,
            preamble: "",
            context: &context,
            requirements: CompilationRequirements::natural(),
        });

        TestResult::from_bool(matches!(
            result,
            Err(TypstCliError::Compile { .. })
        ))
    }

}

fn bundled_font_metrics(text: Vec<u8>) -> TestResult {
    let text = ascii_text(&text);
    if text.is_empty() {
        return TestResult::discard();
    }
    let root = tempfile::tempdir().expect("temporary document root");
    let renderer = renderer();
    let with_rule =
        format!("#show math.equation: set text(font: \"Inter Math\")\n$ \"{text}\"^2 $");
    let without_rule = format!("$ \"{text}\"^2 $");
    let with_rule =
        format!("#set page(width: auto, height: auto, margin: 0pt, fill: none)\n{with_rule}");
    let without_rule =
        format!("#set page(width: auto, height: auto, margin: 0pt, fill: none)\n{without_rule}");
    let bundled = measure(
        &renderer,
        &request(
            &with_rule,
            root.path().to_path_buf(),
            CanvasFit::AsTypeset,
            FragmentKind::InlineMath,
        ),
    );
    let mut fallback_renderer = TypstCliRenderer::new(PathBuf::from("typst"));
    fallback_renderer
        .load_settings(TypstSettings {
            construct_rules: false,
            ..DEFAULT_SETTINGS
        })
        .expect("fallback settings");
    let fallback = measure(
        &fallback_renderer,
        &request(
            &without_rule,
            root.path().to_path_buf(),
            CanvasFit::AsTypeset,
            FragmentKind::InlineMath,
        ),
    );
    assert_contract(&bundled);
    assert_contract(&fallback);

    TestResult::from_bool((bundled.intrinsic_width_px - fallback.intrinsic_width_px).abs() > 0.01)
}

#[test]
fn bundled_fonts_change_metrics_for_varied_text() {
    QuickCheck::new().quickcheck(bundled_font_metrics as fn(Vec<u8>) -> TestResult);
}
