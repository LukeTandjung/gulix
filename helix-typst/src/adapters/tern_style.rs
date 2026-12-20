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
        let diagnostic_error = rgba_css(theme.diagnostic_error);
        let diagnostic_warning = rgba_css(theme.diagnostic_warning);
        let diagnostic_info = rgba_css(theme.diagnostic_info);
        let diagnostic_hint = rgba_css(theme.diagnostic_hint);
        let italic_color = theme
            .markup_italic_fg
            .map(|color| format!("color: {};", rgba_css(color)))
            .unwrap_or_default();
        let bold_color = theme
            .markup_bold_fg
            .map(|color| format!("color: {};", rgba_css(color)))
            .unwrap_or_else(|| "color: inherit;".to_string());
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
            "{editor_selector} {{ --gulix-diag-error: {diagnostic_error}; --gulix-diag-warning: {diagnostic_warning}; --gulix-diag-info: {diagnostic_info}; --gulix-diag-hint: {diagnostic_hint}; --omp-syntaxComment: var(--tk-comment); --omp-syntaxFunction: var(--tk-function); --omp-syntaxKeyword: var(--tk-keyword); --omp-syntaxNumber: var(--tk-number); --omp-syntaxOperator: var(--tk-operator); --omp-syntaxPunctuation: var(--tk-punct); --omp-syntaxString: var(--tk-string); --omp-syntaxType: var(--tk-type); --omp-syntaxVariable: var(--tk-variable); --omp-mdHeading: var(--tk-heading); --omp-mdLink: var(--tk-link); --omp-mdQuote: var(--tk-quote); --omp-mdListBullet: var(--tk-list); }}"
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
            "{editor_selector} .sf-t-typo {{ color: inherit; background: transparent !important; text-decoration-line: underline !important; text-decoration-style: wavy !important; text-decoration-color: var(--gulix-diag-hint) !important; text-decoration-skip-ink: none !important; text-underline-offset: 2px !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-typo.sf-t-error {{ color: inherit; text-decoration-color: var(--gulix-diag-error) !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-typo.sf-t-warning {{ color: inherit; text-decoration-color: var(--gulix-diag-warning) !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-typo.sf-t-dim {{ color: inherit; text-decoration-color: var(--gulix-diag-info) !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-em {{ font-style: italic; {italic_color} }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-strong {{ font-weight: 600; {bold_color} }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-muted {{ color: var(--tk-comment); }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-info {{ color: var(--tk-keyword); }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-accent {{ color: var(--tk-function); }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-success {{ color: var(--tk-string); }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-num {{ color: var(--tk-number); }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-link {{ color: var(--tk-link); }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-pending {{ color: var(--tk-constant); }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-mono {{ color: var(--tk-escape); font-variant-numeric: normal; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-text .sf-t-title {{ color: var(--tk-heading); font: inherit; font-weight: 600; letter-spacing: inherit; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-ed-sel, {editor_selector} .sf-t-mark {{ background-color: var(--gulix-selection-primary-bg) !important; color: inherit !important; border-radius: 0 !important; box-shadow: none !important; }}"
        );
        let _ = writeln!(
            css,
            "{editor_selector} .sf-t-ins {{ background-color: var(--gulix-selection-bg) !important; color: inherit !important; border-radius: 0 !important; box-shadow: none !important; }}"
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
        SyntaxToken::Plain => "--tk-plain",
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
        SyntaxToken::Quote => "--tk-quote",
        SyntaxToken::List => "--tk-list",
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
