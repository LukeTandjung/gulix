//! Application-owned editor host capability. Helix and terminal types stay in the adapter.

use std::{ops::Range, path::PathBuf, sync::Arc};

use helix_core::{Rope, Selection};
use helix_view::document::Mode;
use tern_sdk::{wire::Edit, Key};

use crate::core::{SyntaxToken, Theme};

/// Everything the application needs from the editor for one rendered frame.
pub struct EditorSnapshot {
    pub columns: u32,
    pub dock_rows: Vec<String>,
    pub main: SnapshotMain,
}

/// Main surface content: either ANSI fallback rows or editable preview content.
pub enum SnapshotMain {
    Fallback { rows: Vec<String>, modal_open: bool },
    Content(EditorContent),
}

/// Text emphasis rendered on one highlight span.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextStyle {
    #[default]
    Plain,
    Bold,
    Italic,
    BoldItalic,
}

impl TextStyle {
    pub fn with_italic(self, italic: bool) -> Self {
        let (_, bold) = self.emphasis();
        Self::from_emphasis(italic, bold)
    }

    pub fn with_bold(self, bold: bool) -> Self {
        let (italic, _) = self.emphasis();
        Self::from_emphasis(italic, bold)
    }

    fn emphasis(self) -> (bool, bool) {
        match self {
            Self::Plain => (false, false),
            Self::Bold => (false, true),
            Self::Italic => (true, false),
            Self::BoldItalic => (true, true),
        }
    }

    fn from_emphasis(italic: bool, bold: bool) -> Self {
        match (italic, bold) {
            (false, false) => Self::Plain,
            (false, true) => Self::Bold,
            (true, false) => Self::Italic,
            (true, true) => Self::BoldItalic,
        }
    }
}

/// Resolved syntax and text style for one non-empty range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HighlightStyle {
    pub syntax: SyntaxToken,
    pub text_style: TextStyle,
}

/// One syntax-highlight range in document char offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorHighlight {
    pub range: Range<usize>,
    pub style: HighlightStyle,
}

/// Diagnostic severity rendered on the editable text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
    Hint,
}

/// One document diagnostic in char offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorDiagnostic {
    pub range: Range<usize>,
    pub severity: DiagnosticSeverity,
}

/// Editor viewport facts needed to lay out editable preview segments.
pub struct EditorContent {
    pub text: Rope,
    pub selection: Selection,
    pub gutter_labels: Vec<String>,
    pub gutter_width: u16,
    pub parent_width: u16,
    pub main_height: usize,
    pub diagnostics: Vec<EditorDiagnostic>,
    pub highlights: Arc<[EditorHighlight]>,
}

/// Editing and viewport operations the preview session performs against Helix.
pub trait EditorHost {
    fn current_rope(&self) -> Rope;
    fn current_cursor(&self) -> usize;
    fn select(&mut self, position: usize);
    fn apply_utf16_edit(&mut self, segment_start: usize, segment_utf16_len: usize, edit: &Edit);
    fn dispatch_key(&mut self, key: &Key);
    fn should_close(&self) -> bool;
    fn resize(&mut self, columns: u32);
    fn handle_callbacks(&mut self) -> bool;
    fn mode(&self) -> Mode;
    fn source_root(&self) -> PathBuf;
    fn theme(&self, dark: bool) -> Theme;
    fn snapshot(&mut self) -> anyhow::Result<EditorSnapshot>;
}
