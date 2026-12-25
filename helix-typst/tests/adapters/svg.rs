use std::path::PathBuf;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use helix_typst::{CanvasFit, RenderedFragment, SvgProcessRequest, SvgProcessor, UsvgProcessor};
use quickcheck::{quickcheck, TestResult};

fn request<'a>(
    source_root: &'a PathBuf,
    dark: bool,
    foreground_rgba: [f32; 4],
    canvas_fit: CanvasFit,
) -> SvgProcessRequest<'a> {
    SvgProcessRequest {
        source_root,
        dark,
        foreground_rgba,
        canvas_fit,
    }
}

fn assert_contract(processor: &UsvgProcessor, rendered: &RenderedFragment) {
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
    assert_eq!(width, rendered.intrinsic_width_px);
    assert_eq!(height, rendered.intrinsic_height_px);

    let root = PathBuf::from(".");
    processor
        .process(
            rendered.svg.as_bytes(),
            &request(&root, false, [0.0, 0.0, 0.0, 1.0], CanvasFit::AsTypeset),
        )
        .expect("output SVG must be accepted by usvg");
}

fn collect_element_ids(element: &xmltree::Element, ids: &mut Vec<String>) {
    if let Some(id) = element.attributes.get("id") {
        ids.push(id.clone());
    }
    for child in &element.children {
        if let xmltree::XMLNode::Element(child) = child {
            collect_element_ids(child, ids);
        }
    }
}

fn ink_bounds(svg: &str) -> Option<(f32, f32, f32, f32)> {
    let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default()).ok()?;
    let mut bounds: Option<(f32, f32, f32, f32)> = None;
    for node in tree.root().children() {
        let rect = node.abs_stroke_bounding_box();
        let next = (rect.left(), rect.top(), rect.right(), rect.bottom());
        bounds = Some(match bounds {
            None => next,
            Some(current) => (
                current.0.min(next.0),
                current.1.min(next.1),
                current.2.max(next.2),
                current.3.max(next.3),
            ),
        });
    }
    bounds
}

quickcheck! {
    fn nested_svg_images_expand_at_varied_depths(depth: u8) -> TestResult {
        let processor = UsvgProcessor::new();
        let mut source = String::from(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"40\"><rect width=\"64\" height=\"40\"/></svg>",
        );
        for _ in 0..depth % 8 {
            source = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"40\"><image width=\"64\" height=\"40\" href=\"data:image/svg+xml;base64,{}\"/></svg>",
                BASE64.encode(source),
            );
        }

        let root = PathBuf::from(".");
        let rendered = processor
            .process(
                source.as_bytes(),
                &request(&root, false, [0.0, 0.0, 0.0, 1.0], CanvasFit::AsTypeset),
            )
            .expect("generated vector images must expand");
        assert_contract(&processor, &rendered);

        TestResult::from_bool(!rendered.svg.contains("<image"))
    }

    fn ink_tight_output_contains_varied_rectangle_ink(
        x: i16,
        y: i16,
        width: u8,
        height: u8,
        canvas: u8
    ) -> TestResult {
        let processor = UsvgProcessor::new();
        let canvas = 32 + canvas % 97;
        let x = x % 33 - 16;
        let y = y % 33 - 16;
        let width = 1 + width % 24;
        let height = 1 + height % 24;
        let source = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{canvas}\" height=\"{canvas}\"><rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\"/></svg>",
        );
        let root = PathBuf::from(".");
        let Ok(rendered) = processor.process(
            source.as_bytes(),
            &request(&root, false, [0.0, 0.0, 0.0, 1.0], CanvasFit::InkTight),
        ) else {
            return TestResult::discard();
        };
        assert_contract(&processor, &rendered);
        let Some((left, top, right, bottom)) = ink_bounds(&rendered.svg) else {
            return TestResult::discard();
        };
        let epsilon = 0.01;

        assert!(
            left >= -epsilon
                && top >= -epsilon
                && right <= rendered.intrinsic_width_px + epsilon
                && bottom <= rendered.intrinsic_height_px - 1.0 + epsilon,
            "ink escaped canvas: ({left}, {top}, {right}, {bottom}); dimensions: {}x{}; SVG: {}",
            rendered.intrinsic_width_px,
            rendered.intrinsic_height_px,
            rendered.svg,
        );
        TestResult::passed()
    }

    fn svg_images_follow_theme_polarity(
        dark: bool,
        width: u8,
        height: u8
    ) -> TestResult {
        let processor = UsvgProcessor::new();
        let width = 32 + width % 64;
        let height = 32 + height % 64;
        let nested = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\"><rect width=\"{width}\" height=\"{height}\" fill=\"#ffffff\"/><text x=\"8\" y=\"20\" fill=\"#101820\">Hi</text></svg>"
        );
        let source = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\"><image width=\"{width}\" height=\"{height}\" href=\"data:image/svg+xml;base64,{}\"/></svg>",
            BASE64.encode(nested),
        );
        let root = PathBuf::from(".");
        let rendered = processor
            .process(
                source.as_bytes(),
                &request(&root, dark, [0.0, 0.0, 0.0, 1.0], CanvasFit::AsTypeset),
            )
            .expect("generated nested SVG must expand");
        assert_contract(&processor, &rendered);
        let background_removed = !rendered.svg.contains("#ffffff");
        let text_theme_applied = rendered.svg.contains("#101820") != dark;

        TestResult::from_bool(background_removed && text_theme_applied)
    }

    fn distinct_geometry_path_ids_are_disjoint(first: u8, second: u8) -> TestResult {
        let a = 1 + first % 40;
        let b = 1 + second % 40;
        if a == b {
            return TestResult::discard();
        }
        let processor = UsvgProcessor::new();
        let root = PathBuf::from(".");
        let rendered_ids = |length: u8| {
            let source = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"40\"><path d=\"M0 0 L{length} 0 L{length} 10 Z\"/><path d=\"M0 0 L{length} 0 L{length} 10 Z\"/></svg>",
            );
            let rendered = processor
                .process(
                    source.as_bytes(),
                    &request(&root, false, [0.0, 0.0, 0.0, 1.0], CanvasFit::AsTypeset),
                )
                .expect("deduplicated SVG must process");
            let root = xmltree::Element::parse(rendered.svg.as_bytes()).expect("well-formed SVG");
            let mut ids = Vec::new();
            collect_element_ids(&root, &mut ids);
            ids
        };
        let first_ids = rendered_ids(a);
        let second_ids = rendered_ids(b);

        TestResult::from_bool(
            !first_ids.is_empty()
                && first_ids.len() == 1
                && second_ids.len() == 1
                && first_ids != second_ids,
        )
    }

    fn repeated_path_geometry_deduplicates(dark: bool, first: u8, second: u8) -> TestResult {
        let processor = UsvgProcessor::new();
        let first = format!("#{:02x}1010", 0x10 + first % 0xe0);
        let second = format!("#10{:02x}20", 0x10 + second % 0xe0);
        let source = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"40\"><path fill=\"{first}\" d=\"M0 0 L10 0 L10 10 Z\"/><path fill=\"{second}\" d=\"M0 0 L10 0 L10 10 Z\"/></svg>",
        );
        let root = PathBuf::from(".");
        let rendered = processor
            .process(
                source.as_bytes(),
                &request(&root, dark, [0.0, 0.0, 0.0, 1.0], CanvasFit::AsTypeset),
            )
            .expect("deduplicated SVG must accept theme");
        assert_contract(&processor, &rendered);
        let deduplicated = rendered.svg.contains("<defs")
            && rendered.svg.contains("<use")
            && rendered.svg.matches(" d=\"").count() == 1;

        TestResult::from_bool(deduplicated)
    }

    fn top_level_theme_preserves_foreground_colour(dark: bool, channel: u8) -> TestResult {
        let processor = UsvgProcessor::new();
        let channel = 1 + channel % 255;
        let inverted = 255 - channel;
        let foreground_rgba = [
            f32::from(channel) / 255.0,
            f32::from(inverted) / 255.0,
            f32::from(channel) / 255.0,
            1.0,
        ];
        let foreground = format!("#{channel:02x}{inverted:02x}{channel:02x}");
        let source = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"40\"><rect width=\"64\" height=\"40\" fill=\"#ffffff\"/><rect x=\"8\" y=\"8\" width=\"16\" height=\"16\" fill=\"{foreground}\"/></svg>",
        );
        let root = PathBuf::from(".");
        let rendered = processor
            .process(
                source.as_bytes(),
                &request(&root, dark, foreground_rgba, CanvasFit::AsTypeset),
            )
            .expect("top-level artwork must accept theme");
        assert_contract(&processor, &rendered);
        let foreground_preserved = rendered.svg.contains(&foreground);
        let background_recoloured = rendered.svg.contains("#ffffff") != dark;

        TestResult::from_bool(foreground_preserved && background_recoloured)
    }
}
