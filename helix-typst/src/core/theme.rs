//! Pure theme contrast decisions for transparent preview pages.

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const MIN_TEXT_CONTRAST_RATIO: f32 = 4.5;

/// Theme polarity used when preprocessing embedded SVG artwork.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SvgTheme {
    pub dark: bool,
}

impl SvgTheme {
    pub fn from_background(background: [f32; 4]) -> Self {
        Self {
            dark: is_dark_background(background),
        }
    }
}

/// Picks the highest-contrast neutral text color for a theme background.
pub fn contrast_text_rgba(background: [f32; 4]) -> [f32; 4] {
    if is_dark_background(background) {
        WHITE
    } else {
        BLACK
    }
}

fn is_dark_background(background: [f32; 4]) -> bool {
    relative_luminance(background) < 0.5
}

/// Keeps a readable theme foreground, falling back to a contrasting neutral.
pub fn ensure_contrast(foreground: [f32; 4], background: [f32; 4]) -> [f32; 4] {
    if contrast_ratio(foreground, background) >= MIN_TEXT_CONTRAST_RATIO {
        foreground
    } else {
        contrast_text_rgba(background)
    }
}

fn contrast_ratio(first: [f32; 4], second: [f32; 4]) -> f32 {
    let first = relative_luminance(first);
    let second = relative_luminance(second);
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

fn relative_luminance([red, green, blue, _]: [f32; 4]) -> f32 {
    0.2126 * linearize(red) + 0.7152 * linearize(green) + 0.0722 * linearize(blue)
}

fn linearize(channel: f32) -> f32 {
    let channel = channel.clamp(0.0, 1.0);
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}
