//! Pure theme model and contrast decisions for the editor surface and previews.

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const MIN_TEXT_CONTRAST_RATIO: f32 = 4.5;

/// Syntax token categories mapped from Helix theme scopes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyntaxToken {
    #[default]
    Plain,
    Comment,
    Doc,
    Keyword,
    Function,
    Macro,
    Variable,
    Property,
    String,
    Escape,
    Number,
    Constant,
    Type,
    Tag,
    Heading,
    Link,
    Operator,
    Punctuation,
    Inserted,
    Deleted,
    Quote,
    List,
}

/// Resolved theme used for the editor surface, previews, and embedded SVG artwork.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub background: [f32; 4],
    pub text: [f32; 4],
    pub gutter: [f32; 4],
    pub cursor_primary_fg: [f32; 4],
    pub cursor_primary_bg: [f32; 4],
    pub cursor_secondary_fg: [f32; 4],
    pub cursor_secondary_bg: [f32; 4],
    pub selection_primary: [f32; 4],
    pub selection: [f32; 4],
    pub syntax: [(SyntaxToken, [f32; 4]); 22],
    pub markup_italic_fg: Option<[f32; 4]>,
    pub markup_bold_fg: Option<[f32; 4]>,
    pub diagnostic_error: [f32; 4],
    pub diagnostic_warning: [f32; 4],
    pub diagnostic_info: [f32; 4],
    pub diagnostic_hint: [f32; 4],
}

impl Theme {
    /// Picks the highest-contrast neutral text color for a background.
    pub fn contrast_text(background: [f32; 4]) -> [f32; 4] {
        if is_dark_background(background) {
            WHITE
        } else {
            BLACK
        }
    }

    /// Keeps a readable foreground, falling back to a contrasting neutral.
    pub fn ensure_contrast(foreground: [f32; 4], background: [f32; 4]) -> [f32; 4] {
        if contrast_ratio(foreground, background) >= MIN_TEXT_CONTRAST_RATIO {
            foreground
        } else {
            Self::contrast_text(background)
        }
    }

    /// Resolves one cursor scope into concrete foreground and background colors.
    pub fn resolve_cursor(
        fg: Option<[f32; 4]>,
        bg: Option<[f32; 4]>,
        reversed: bool,
        text: [f32; 4],
        background: [f32; 4],
    ) -> ([f32; 4], [f32; 4]) {
        match (fg, bg) {
            (Some(fg), Some(bg)) => (fg, bg),
            (None, Some(bg)) => (Self::contrast_text(bg), bg),
            (Some(fg), None) if reversed => (background, fg),
            (Some(fg), None) => (Self::contrast_text(fg), fg),
            (None, None) => (background, text),
        }
    }

    /// Resolves primary and secondary selection backgrounds with theme fallbacks.
    pub fn resolve_selections(
        primary: Option<[f32; 4]>,
        selection: Option<[f32; 4]>,
        dark: bool,
    ) -> ([f32; 4], [f32; 4]) {
        let fallback = if dark {
            [59.0 / 255.0, 50.0 / 255.0, 96.0 / 255.0, 1.0]
        } else {
            [214.0 / 255.0, 208.0 / 255.0, 245.0 / 255.0, 1.0]
        };
        let primary = primary.unwrap_or(fallback);
        let selection = selection.unwrap_or(primary);
        (primary, selection)
    }
}

fn is_dark_background(background: [f32; 4]) -> bool {
    relative_luminance(background) < 0.5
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
