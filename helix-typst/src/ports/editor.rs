//! Application-owned editor host capability. Helix and terminal types stay in the adapter.

use std::path::PathBuf;

use helix_core::{Rope, Selection};
use helix_view::document::Mode;
use tern_sdk::{wire::Edit, Key};

use crate::core::Theme;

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

/// Editor viewport facts needed to lay out editable preview segments.
pub struct EditorContent {
    pub text: Rope,
    pub selection: Selection,
    pub gutter_labels: Vec<String>,
    pub gutter_width: u16,
    pub parent_width: u16,
    pub main_height: usize,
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
