//! `usvg`/`xmltree` implementation of the app-owned SVG operations.
//!
//! Successful fragments have well-formed SVG with finite, positive canvas dimensions
//! matching their intrinsic dimensions. Integration tests cover these external guarantees.

use std::sync::{Arc, LazyLock};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use xmltree::{Element, XMLNode};

use crate::{
    core::{
        apply_svg_theme, deduplicate_paths, plan_canvas_fit, recolor_svg_for_dark_theme, InkBounds,
        MAX_SVG_IMAGE_DEPTH,
    },
    ports::{CanvasFit, RenderedFragment, SvgProcessRequest, SvgProcessor},
};

static SYSTEM_FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut database = usvg::fontdb::Database::new();
    database.load_system_fonts();
    Arc::new(database)
});

#[derive(Clone)]
pub struct UsvgProcessor {
    fontdb: Arc<usvg::fontdb::Database>,
}

impl UsvgProcessor {
    pub fn new() -> Self {
        Self {
            fontdb: SYSTEM_FONTS.clone(),
        }
    }
}

#[derive(Debug)]
pub enum SvgError {
    InvalidSvg(String),
}

impl SvgProcessor for UsvgProcessor {
    type Error = SvgError;

    fn process(
        &self,
        svg: &[u8],
        request: &SvgProcessRequest<'_>,
    ) -> Result<RenderedFragment, Self::Error> {
        // Keep original embedded image payloads that usvg would rewrite as paths.
        let original_svg =
            Element::parse(svg).map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
        let mut original_images = Vec::new();
        collect_image_hrefs(&original_svg, &mut original_images);

        // Resolve fonts and resources, then serialize into compact mutable XML.
        let mut usvg_options = usvg::Options::default();
        usvg_options.resources_dir = Some(request.source_root.to_path_buf());
        usvg_options.fontdb = self.fontdb.clone();
        let tree = usvg::Tree::from_data(svg, &usvg_options)
            .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
        let canvas = tree.size();

        let mut write_options = usvg::WriteOptions::default();
        write_options.indent = usvg::Indent::None;
        write_options.coordinates_precision = 2;
        write_options.transforms_precision = 3;
        let serialized = tree.to_string(&write_options);

        let mut svg = Element::parse(serialized.as_bytes())
            .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
        if svg.name == "svg" {
            svg.attributes.insert(
                "viewBox".into(),
                format!("0 0 {} {}", canvas.width(), canvas.height()),
            );
        }
        deduplicate_paths(&mut svg);

        // Restore nested SVG sources so text stays text and output stays under Tern's limit.
        let mut serialized_images = Vec::new();
        collect_image_nodes(&mut svg, &mut serialized_images);
        if serialized_images.len() == original_images.len() {
            for (element, href) in serialized_images.into_iter().zip(original_images) {
                element.attributes.insert("href".into(), href);
            }
        }

        // Theme the top-level document, then expand embedded SVGs in place.
        if request.dark {
            let foreground: palette::Srgb<u8> = palette::Srgb::new(
                request.foreground_rgba[0],
                request.foreground_rgba[1],
                request.foreground_rgba[2],
            )
            .into_format();
            recolor_svg_for_dark_theme(
                &mut svg,
                Some([foreground.red, foreground.green, foreground.blue]),
            );
        }
        expand_embedded_images(&mut svg, request.dark)?;

        // Apply the canvas policy; the usvg tree keeps the original bounds for fitting.
        let mut width = canvas.width();
        let mut height = canvas.height();
        if request.canvas_fit == CanvasFit::InkTight {
            let mut bounds: Option<InkBounds> = None;
            for node in tree.root().children() {
                let rect = node.abs_stroke_bounding_box();
                let next = InkBounds {
                    left: rect.left(),
                    top: rect.top(),
                    right: rect.right(),
                    bottom: rect.bottom(),
                };
                bounds = Some(match bounds {
                    None => next,
                    Some(current) => InkBounds {
                        left: current.left.min(next.left),
                        top: current.top.min(next.top),
                        right: current.right.max(next.right),
                        bottom: current.bottom.max(next.bottom),
                    },
                });
            }
            if let Some(ink) = bounds {
                let plan =
                    plan_canvas_fit(ink).map_err(|message| SvgError::InvalidSvg(message.into()))?;
                if svg.name != "svg" {
                    return Err(SvgError::InvalidSvg(
                        "simplified SVG root is not <svg>".into(),
                    ));
                }
                if !plan.transform.is_empty() {
                    let mut group = Element::new("g");
                    group.attributes.insert("transform".into(), plan.transform);
                    group.children = std::mem::take(&mut svg.children);
                    svg.children = vec![XMLNode::Element(group)];
                }
                svg.attributes
                    .insert("width".into(), plan.width.to_string());
                svg.attributes
                    .insert("height".into(), plan.height.to_string());
                svg.attributes.insert(
                    "viewBox".into(),
                    format!("0 0 {} {}", plan.width, plan.height),
                );
                width = plan.width;
                height = plan.height;
            }
        }

        let mut bytes = Vec::new();
        svg.write(&mut bytes)
            .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
        let svg =
            String::from_utf8(bytes).map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
        Ok(RenderedFragment {
            svg,
            intrinsic_width_px: width,
            intrinsic_height_px: height,
        })
    }
}

/// Replaces embedded base64 SVG images with ordinary XML groups, preserving
/// their layout offsets. Raster images and excessive nesting are rejected.
fn expand_embedded_images(svg: &mut Element, dark: bool) -> Result<(), SvgError> {
    let mut pending = vec![(0, svg)];

    while let Some((depth, element)) = pending.pop() {
        for child in &mut element.children {
            let XMLNode::Element(child_element) = child else {
                continue;
            };
            if child_element.name != "image" {
                pending.push((depth, child_element));
                continue;
            }
            if depth > MAX_SVG_IMAGE_DEPTH {
                return Err(SvgError::InvalidSvg(
                    "nested SVG image depth exceeds 16".into(),
                ));
            }

            let href = child_element
                .attributes
                .get("href")
                .or_else(|| child_element.attributes.get("xlink:href"));
            let Some(encoded) =
                href.and_then(|href| href.strip_prefix("data:image/svg+xml;base64,"))
            else {
                return Err(SvgError::InvalidSvg(
                    "raster images are not supported by the Tern SVG path".into(),
                ));
            };
            let encoded: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = BASE64
                .decode(encoded.as_bytes())
                .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
            let nested = String::from_utf8(bytes)
                .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
            let mut nested = Element::parse(nested.as_bytes())
                .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
            apply_svg_theme(&mut nested, dark);

            let x = child_element
                .attributes
                .get("x")
                .and_then(|value| value.parse::<f32>().ok())
                .unwrap_or(0.0);
            let y = child_element
                .attributes
                .get("y")
                .and_then(|value| value.parse::<f32>().ok())
                .unwrap_or(0.0);
            let mut group = Element::new("g");
            if x != 0.0 || y != 0.0 {
                group
                    .attributes
                    .insert("transform".into(), format!("translate({x} {y})"));
            }
            group.children = nested.children;
            *child_element = group;
            pending.push((depth + 1, child_element));
        }
    }

    Ok(())
}

fn collect_image_hrefs(element: &Element, hrefs: &mut Vec<String>) {
    for child in &element.children {
        let XMLNode::Element(child) = child else {
            continue;
        };
        if child.name == "image" {
            if let Some(href) = child
                .attributes
                .get("href")
                .or_else(|| child.attributes.get("xlink:href"))
            {
                hrefs.push(href.clone());
            }
        }
        collect_image_hrefs(child, hrefs);
    }
}

fn collect_image_nodes<'a>(element: &'a mut Element, images: &mut Vec<&'a mut Element>) {
    for child in &mut element.children {
        let XMLNode::Element(child) = child else {
            continue;
        };
        if child.name == "image" {
            images.push(child);
        } else {
            collect_image_nodes(child, images);
        }
    }
}
