use std::fmt::Write;

use crate::core::{SyntaxToken, Theme};

/// Tern stylesheet serialization for the editor surface.
pub struct Style;

impl Style {
    /// Stylesheet aligning Tern's editor chrome and syntax colors with Helix.
    pub fn surface_css(theme: &Theme) -> String {
        let background = rgba_css(theme.background);
        let text = rgba_css(theme.text);
        let gutter = rgba_css(theme.gutter);
        let cursor_fg = rgba_css(theme.cursor_primary_fg);
        let cursor_bg = rgba_css(theme.cursor_primary_bg);
        let secondary_cursor_fg = rgba_css(theme.cursor_secondary_fg);
        let secondary_cursor_bg = rgba_css(theme.cursor_secondary_bg);
        let selection_primary = rgba_css(theme.selection_primary);
        let selection = rgba_css(theme.selection);
        let mut token_css = String::new();
        for (token, color) in theme.syntax {
            let _ = write!(
                token_css,
                "{}: {}; ",
                token_variable(token),
                rgba_css(color)
            );
        }

        let editor_selector =
            ".sf-editor:is([data-role^='gulix-editor'], [data-role^='gulix-inline-editor'])";
        let mut css = String::new();
        let _ = writeln!(
            css,
            ".sf-region, .sf-rows, .sf-row, .sf-col, .sf-status, .sf-ansi {{ background-color: {background} !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-rows, .sf-row, .sf-status {{ width: 100% !important; max-width: none !important; margin: 0 !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-row[data-role='gulix-segment'] {{ width: auto !important; min-width: 0 !important; max-width: none !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-col[data-role='gulix-dock'] {{ background-color: transparent !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-dock {{ background-color: transparent !important; }}"
        );
        let _ = writeln!(css, ".sf-rows-mark {{ display: none !important; }}");
        let _ = writeln!(
            css,
            "{editor_selector} {{ background: transparent !important; box-shadow: none !important; border-radius: 0 !important; padding: 0 !important; gap: 0 !important; color: {text} !important; --tv-fg: {text} !important; --tv-cur: {cursor_bg} !important; --gulix-cursor-bg: {cursor_bg} !important; --gulix-cursor-fg: {cursor_fg} !important; --gulix-secondary-cursor-bg: {secondary_cursor_bg} !important; --gulix-secondary-cursor-fg: {secondary_cursor_fg} !important; --gulix-selection-primary-bg: {selection_primary} !important; --gulix-selection-bg: {selection} !important; {token_css} }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor[data-role^='gulix-editor'] {{ width: 100% !important; min-width: 0 !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor[data-role^='gulix-inline-editor'] {{ width: auto !important; flex: 0 1 auto !important; min-width: 0 !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor.focused {{ background: transparent !important; box-shadow: none !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor .sf-ed-thumb {{ display: none !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor[data-role$='-block'] .sf-caret {{ width: var(--sf-cw, 0.6em) !important; height: 1lh !important; border-radius: 0 !important; background: var(--gulix-cursor-bg) !important; opacity: 1 !important; animation: none !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor[data-role$='-bar'] .sf-caret {{ width: 2px !important; height: 1lh !important; border-radius: 1px !important; background: var(--gulix-cursor-bg) !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor[data-role$='-underline'] .sf-caret {{ width: var(--sf-cw, 0.6em) !important; height: 2px !important; top: calc(1lh - 2px) !important; border-radius: 0 !important; background: var(--gulix-cursor-bg) !important; opacity: 1 !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor:not(.focused) .sf-caret, .sf-editor[data-role$='-hidden'] .sf-caret {{ display: none !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-editor .sf-ed-gutter {{ color: {gutter} !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-sel, {editor_selector} .sf-t-mark {{ background-color: var(--gulix-selection-primary-bg) !important; color: inherit !important; border-radius: 0 !important; box-shadow: none !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-strong {{ background-color: var(--gulix-selection-bg) !important; color: inherit !important; font-weight: inherit !important; border-radius: 0 !important; box-shadow: none !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-code {{ background-color: var(--gulix-cursor-bg) !important; color: var(--gulix-cursor-fg) !important; padding: 0 !important; border-radius: 0 !important; box-shadow: none !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-code * {{ color: var(--gulix-cursor-fg) !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-del {{ background-color: var(--gulix-secondary-cursor-bg) !important; color: var(--gulix-secondary-cursor-fg) !important; text-decoration: none !important; border-radius: 0 !important; box-shadow: none !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-del * {{ color: var(--gulix-secondary-cursor-fg) !important; text-decoration: none !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-text[data-role='gulix-line-number'], .sf-text[data-role='gulix-preview-gutter'] {{ color: {gutter} !important; white-space: pre !important; }}"
        );
        let _ = writeln!(
            css,
            ".sf-row[data-role='gulix-inline-line'] {{ gap: 0 !important; align-items: baseline !important; }}"
        );
        css
    }
}

fn token_variable(token: SyntaxToken) -> &'static str {
    match token {
        SyntaxToken::Comment => "--tk-comment",
        SyntaxToken::Doc => "--tk-doc",
        SyntaxToken::Keyword => "--tk-keyword",
        SyntaxToken::Function => "--tk-function",
        SyntaxToken::Macro => "--tk-macro",
        SyntaxToken::Variable => "--tk-variable",
        SyntaxToken::Property => "--tk-property",
        SyntaxToken::String => "--tk-string",
        SyntaxToken::Escape => "--tk-escape",
        SyntaxToken::Number => "--tk-number",
        SyntaxToken::Constant => "--tk-constant",
        SyntaxToken::Type => "--tk-type",
        SyntaxToken::Tag => "--tk-tag",
        SyntaxToken::Heading => "--tk-heading",
        SyntaxToken::Link => "--tk-link",
        SyntaxToken::Operator => "--tk-operator",
        SyntaxToken::Punctuation => "--tk-punct",
        SyntaxToken::Inserted => "--tk-inserted",
        SyntaxToken::Deleted => "--tk-deleted",
    }
}

fn rgba_css(rgba: [f32; 4]) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (rgba[0] * 255.0).round() as u8,
        (rgba[1] * 255.0).round() as u8,
        (rgba[2] * 255.0).round() as u8,
    )
}
