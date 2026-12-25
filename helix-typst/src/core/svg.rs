//! Pure SVG document policies shared by rendering adapters.

use std::collections::HashMap;

use palette::{FromColor, Hsl, Srgb};
use xmltree::{Element, XMLNode};

/// Deepest nested SVG image chain accepted before expansion fails.
pub const MAX_SVG_IMAGE_DEPTH: usize = 16;

const CANVAS_MARGIN_PX: f32 = 1.0;

/// Stroke-inclusive visible drawing bounds in canvas coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkBounds {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Translation, scale, and canvas size for tight ink fitting.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasFitPlan {
    pub transform: String,
    pub width: f32,
    pub height: f32,
}

/// Computes a canvas transform and size that trims side slack while keeping
/// overflowing ink from clipping and preserving the lowest ink point.
pub fn plan_canvas_fit(ink: InkBounds) -> Result<CanvasFitPlan, &'static str> {
    let InkBounds {
        left,
        top,
        right,
        bottom,
    } = ink;
    if !(right > left && bottom > top && bottom > 0.0) {
        return Err("ink bounds are empty, inverted, or above the canvas baseline");
    }

    let scale = if top < 0.0 {
        (bottom / (bottom - top)).clamp(f32::MIN_POSITIVE, 1.0)
    } else {
        1.0
    };
    // Keeping the lowest ink point fixed means ty = bottom * (1 - scale).
    let shift_x = CANVAS_MARGIN_PX - scale * left;
    let shift_y = bottom * (1.0 - scale);
    let width = (scale * (right - left) + 2.0 * CANVAS_MARGIN_PX).max(1.0);
    let height = (bottom + CANVAS_MARGIN_PX).max(1.0);
    let has_scale = (scale - 1.0).abs() > f32::EPSILON;
    let has_shift = shift_x != 0.0 || shift_y != 0.0;
    let transform = match (has_scale, has_shift) {
        (true, _) => format!("translate({shift_x} {shift_y}) scale({scale})"),
        (false, true) => format!("translate({shift_x} {shift_y})"),
        (false, false) => String::new(),
    };

    Ok(CanvasFitPlan {
        transform,
        width,
        height,
    })
}

/// Replaces repeated path geometry with `<defs>` entries and `<use>` references.
/// Typst expands glyphs into many paths; deduplication keeps large diagrams
/// under Tern's SVG size limit. IDs hash the geometry so independently mounted
/// SVGs never reference each other's definitions.
pub fn deduplicate_paths(svg: &mut Element) {
    let mut total = 0usize;
    let mut unique = Vec::new();
    let mut index = HashMap::new();
    collect_path_data(svg, &mut total, &mut unique, &mut index);
    if unique.is_empty() || unique.len() == total {
        return;
    }

    replace_paths_with_uses(svg, &index);
    let mut defs = Element::new("defs");
    for (id, data) in unique {
        let mut path = Element::new("path");
        path.attributes.insert("id".into(), id);
        path.attributes.insert("d".into(), data);
        defs.children.push(XMLNode::Element(path));
    }
    svg.children.insert(0, XMLNode::Element(defs));
}

fn path_id(data: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("p{hash:016x}")
}

fn collect_path_data(
    element: &Element,
    total: &mut usize,
    unique: &mut Vec<(String, String)>,
    index: &mut HashMap<String, String>,
) {
    if element.name == "path" {
        if let Some(data) = element.attributes.get("d") {
            *total += 1;
            if !index.contains_key(data) {
                let id = path_id(data);
                index.insert(data.clone(), id.clone());
                unique.push((id, data.clone()));
            }
        }
    }
    for child in &element.children {
        if let XMLNode::Element(child) = child {
            collect_path_data(child, total, unique, index);
        }
    }
}

fn replace_paths_with_uses(element: &mut Element, index: &HashMap<String, String>) {
    if element.name == "path" {
        if let Some(data) = element.attributes.remove("d") {
            let Some(id) = index.get(&data) else {
                element.attributes.insert("d".into(), data);
                return;
            };
            element.name = "use".into();
            element.attributes.insert("href".into(), format!("#{id}"));
            if element
                .attributes
                .get("stroke")
                .is_some_and(|value| value == "none")
            {
                element.attributes.remove("stroke");
            }
            if element
                .attributes
                .get("visibility")
                .is_some_and(|value| value == "visible")
            {
                element.attributes.remove("visibility");
            }
            return;
        }
    }
    for child in &mut element.children {
        if let XMLNode::Element(child) = child {
            replace_paths_with_uses(child, index);
        }
    }
}

/// Removes full-canvas white backgrounds and applies dark-mode recolouring.
pub fn apply_svg_theme(svg: &mut Element, dark: bool) {
    let canvas_size = svg
        .attributes
        .get("viewBox")
        .and_then(|view_box| {
            let mut values = view_box
                .split_whitespace()
                .filter_map(|part| part.parse::<f32>().ok());
            values.next()?;
            values.next()?;
            Some((values.next()?, values.next()?))
        })
        .or_else(|| Some((svg_number(svg, "width")?, svg_number(svg, "height")?)));
    if let Some((width, height)) = canvas_size {
        remove_full_canvas_backgrounds(svg, width, height);
    }
    if dark {
        recolor_svg_for_dark_theme(svg, None);
    }
}

fn svg_number(element: &Element, name: &str) -> Option<f32> {
    let value = element.attributes.get(name)?.trim();
    let value = value
        .strip_suffix("px")
        .or_else(|| value.strip_suffix("pt"))
        .unwrap_or(value);
    value.parse().ok()
}

fn remove_full_canvas_backgrounds(element: &mut Element, width: f32, height: f32) {
    element.children.retain(|node| {
        let XMLNode::Element(child) = node else {
            return true;
        };
        !is_full_canvas_white_rect(child, width, height)
    });
    for child in &mut element.children {
        if let XMLNode::Element(child) = child {
            remove_full_canvas_backgrounds(child, width, height);
        }
    }
}

fn is_full_canvas_white_rect(rect: &Element, width: f32, height: f32) -> bool {
    if rect.name != "rect" {
        return false;
    }
    let Some(fill) = rect
        .attributes
        .get("fill")
        .and_then(|value| value.trim().parse::<Srgb<u8>>().ok())
    else {
        return false;
    };
    if fill.red < 240 || fill.green < 240 || fill.blue < 240 {
        return false;
    }

    let x = svg_number(rect, "x").unwrap_or(0.0);
    let y = svg_number(rect, "y").unwrap_or(0.0);
    let rect_width = svg_number(rect, "width").unwrap_or(0.0);
    let rect_height = svg_number(rect, "height").unwrap_or(0.0);

    x.abs() <= 0.5
        && y.abs() <= 0.5
        && (rect_width - width).abs() <= 1.0
        && (rect_height - height).abs() <= 1.0
}

/// Lightness-inverts hex fill and stroke colours; `skip` preserves one RGB value.
pub fn recolor_svg_for_dark_theme(element: &mut Element, skip: Option<[u8; 3]>) {
    for name in ["fill", "stroke", "stop-color", "flood-color"] {
        if let Some(value) = element.attributes.get_mut(name) {
            let Ok(rgb) = value.trim().parse::<Srgb<u8>>() else {
                continue;
            };
            if skip == Some([rgb.red, rgb.green, rgb.blue]) {
                continue;
            }
            let mut hsl = Hsl::from_color(rgb.into_format::<f32>());
            hsl.lightness = 1.0 - hsl.lightness;
            let rgb: Srgb<u8> = Srgb::from_color(hsl).into_format();
            *value = format!("#{rgb:x}");
        }
    }
    for child in &mut element.children {
        if let XMLNode::Element(child) = child {
            recolor_svg_for_dark_theme(child, skip);
        }
    }
}
