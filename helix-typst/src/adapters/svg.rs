//! `usvg`/`xmltree` implementation of the app-owned SVG operations.
//!
//! Successful fragments have well-formed SVG with finite, positive canvas dimensions
//! matching their intrinsic dimensions. Integration tests cover these external guarantees.

use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use xmltree::{Element, XMLNode};

use crate::ports::{InkBounds, RenderedFragment, SvgProcessor};

static SYSTEM_FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();

#[derive(Clone)]
pub struct UsvgProcessor {
    fontdb: Arc<usvg::fontdb::Database>,
}

impl UsvgProcessor {
    pub fn new() -> Self {
        let fontdb = SYSTEM_FONTS
            .get_or_init(|| {
                let mut database = usvg::fontdb::Database::new();
                database.load_system_fonts();
                Arc::new(database)
            })
            .clone();
        Self { fontdb }
    }
}

/// Retains the parsed `usvg` tree for ink geometry and the mutable XML tree for edits.
pub struct UsvgDocument {
    tree: usvg::Tree,
    svg: Element,
}

#[derive(Debug)]
pub enum SvgError {
    InvalidSvg(String),
}

impl SvgProcessor for UsvgProcessor {
    type Document = UsvgDocument;
    type Error = SvgError;

    /// Parses raw SVG with `usvg`, resolves local resources, and normalises it
    /// into a mutable XML document. The original tree remains available for bounds.
    fn simplify(&self, svg: &[u8], source_root: &PathBuf) -> Result<Self::Document, Self::Error> {
        let original_svg =
            Element::parse(svg).map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
        let mut original_images = Vec::new();
        collect_image_hrefs(&original_svg, &mut original_images);

        let mut options = usvg::Options::default();
        options.resources_dir = Some(source_root.to_path_buf());
        options.fontdb = self.fontdb.clone();
        let tree = usvg::Tree::from_data(svg, &options)
            .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
        let serialized = tree.to_string(&write_options());
        let mut svg = Element::parse(serialized.as_bytes())
            .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
        let size = tree.size();
        if svg.name == "svg" {
            svg.attributes.insert(
                "viewBox".into(),
                format!("0 0 {} {}", size.width(), size.height()),
            );
        }

        // `usvg` rewrites nested SVGs as paths. Restore the original embedded SVG
        // sources so text stays as text and the document fits Tern's blob limit.
        let mut serialized_images = Vec::new();
        collect_image_nodes(&mut svg, &mut serialized_images);
        if serialized_images.len() == original_images.len() {
            for (element, href) in serialized_images.into_iter().zip(original_images) {
                element.attributes.insert("href".into(), href);
            }
        }

        Ok(UsvgDocument { tree, svg })
    }

    /// Replaces embedded base64 SVG images with ordinary XML groups. Nested
    /// vectors are expanded iteratively; unsupported raster images and excessive
    /// nesting are rejected. The `usvg` tree used for ink bounds is left unchanged.
    fn expand_images(&self, mut document: Self::Document) -> Result<Self::Document, Self::Error> {
        let mut pending = vec![(0, &mut document.svg)];

        while let Some((depth, element)) = pending.pop() {
            for child in &mut element.children {
                let XMLNode::Element(child_element) = child else {
                    continue;
                };
                if child_element.name != "image" {
                    pending.push((depth, child_element));
                    continue;
                }
                if depth > 16 {
                    return Err(SvgError::InvalidSvg(
                        "nested SVG image depth exceeds 16".into(),
                    ));
                }

                let href = child_element
                    .attributes
                    .get("href")
                    .or_else(|| child_element.attributes.get("xlink:href"))
                    .cloned();
                let encoded = href
                    .as_deref()
                    .and_then(|href| href.strip_prefix("data:image/svg+xml;base64,"))
                    .ok_or_else(|| {
                        SvgError::InvalidSvg(
                            "raster images are not supported by the Tern SVG path".into(),
                        )
                    })?;
                let encoded: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
                let bytes = BASE64
                    .decode(encoded.as_bytes())
                    .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
                let nested = String::from_utf8(bytes)
                    .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;
                let nested = Element::parse(nested.as_bytes())
                    .map_err(|error| SvgError::InvalidSvg(error.to_string()))?;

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

        Ok(document)
    }

    /// Unions the absolute, stroke-inclusive bounds of every root drawing node.
    /// Returns `None` when the document has no measurable visible ink.
    fn ink_bounds(&self, document: &Self::Document) -> Option<InkBounds> {
        let mut bounds: Option<InkBounds> = None;
        for node in document.tree.root().children() {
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
        bounds
    }

    /// Serializes the document without changing its canvas and takes the
    /// intrinsic dimensions from the original `usvg` canvas.
    fn into_fragment(&self, document: Self::Document) -> RenderedFragment {
        let size = document.tree.size();
        let mut bytes = Vec::new();
        document
            .svg
            .write(&mut bytes)
            .expect("writing XML to a byte vector cannot fail");
        let svg = String::from_utf8(bytes).expect("xmltree emits UTF-8");
        RenderedFragment {
            svg,
            intrinsic_width_px: size.width(),
            intrinsic_height_px: size.height(),
        }
    }

    /// Trims side slack around visible ink. If ink extends above the canvas,
    /// scales the drawing about its lowest ink point to avoid clipping without
    /// moving that baseline. Dimensions come from the rewritten canvas.
    fn fit_canvas_to_ink(
        &self,
        document: Self::Document,
        ink: InkBounds,
    ) -> Result<RenderedFragment, Self::Error> {
        const MARGIN_PX: f32 = 1.0;
        let InkBounds {
            left,
            top,
            right,
            bottom,
        } = ink;
        if !(right > left && bottom > top && bottom > 0.0) {
            return Err(SvgError::InvalidSvg(
                "ink bounds are empty, inverted, or above the canvas baseline".into(),
            ));
        }

        let scale = if top < 0.0 {
            (bottom / (bottom - top)).clamp(f32::MIN_POSITIVE, 1.0)
        } else {
            1.0
        };
        // Keeping the lowest ink point fixed means ty = bottom * (1 - scale).
        let shift_x = MARGIN_PX - scale * left;
        let shift_y = bottom * (1.0 - scale);
        let width = (scale * (right - left) + 2.0 * MARGIN_PX).max(1.0);
        let height = (bottom + MARGIN_PX).max(1.0);
        let has_scale = (scale - 1.0).abs() > f32::EPSILON;
        let has_shift = shift_x != 0.0 || shift_y != 0.0;
        let transform = match (has_scale, has_shift) {
            (true, _) => format!("translate({shift_x} {shift_y}) scale({scale})"),
            (false, true) => format!("translate({shift_x} {shift_y})"),
            (false, false) => String::new(),
        };

        let mut svg = document.svg;
        if svg.name != "svg" {
            return Err(SvgError::InvalidSvg(
                "simplified SVG root is not <svg>".into(),
            ));
        }
        if !transform.is_empty() {
            let mut group = Element::new("g");
            group.attributes.insert("transform".into(), transform);
            group.children = std::mem::take(&mut svg.children);
            svg.children = vec![XMLNode::Element(group)];
        }
        svg.attributes.insert("width".into(), width.to_string());
        svg.attributes.insert("height".into(), height.to_string());
        svg.attributes
            .insert("viewBox".into(), format!("0 0 {width} {height}"));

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

fn write_options() -> usvg::WriteOptions {
    let mut options = usvg::WriteOptions::default();
    options.indent = usvg::Indent::None;
    options.coordinates_precision = 2;
    options.transforms_precision = 3;
    options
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
