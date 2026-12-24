use std::{path::Path, path::PathBuf, sync::Arc};

use arc_swap::{access::Map, ArcSwap};
use futures_util::{FutureExt, StreamExt};
use helix_core::{diagnostic::Severity, syntax, Rope, Selection, Transaction};
use helix_loader::workspace_trust::WorkspaceTrust;
use helix_lsp::LspProgressMap;
use helix_view::{
    document::Mode,
    editor::{Action, BufferLine, Editor, GutterType},
    graphics::{Color, Modifier, Rect},
    input::{Event, KeyCode, KeyEvent, KeyModifiers},
    theme, Document, DocumentId, Theme as HelixTheme,
};
use tern_sdk::{wire::Edit, Key};
use tui::buffer::Buffer;

use helix_term::{
    compositor::{Compositor, Context as InputContext},
    config::{Config, ConfigLoadError},
    job::Jobs,
    keymap::Keymaps,
    ui::{EditorView, Prompt},
};

use crate::{
    adapters::ansi::{apply_cursor, AnsiWriter},
    core::{SyntaxToken, TerminalLayout, Theme},
    ports::{
        DiagnosticSeverity, EditorContent, EditorDiagnostic, EditorHighlight, EditorHost,
        EditorSnapshot, HighlightStyle, SnapshotMain,
    },
};

/// Cached syntax highlights for the active document revision and theme.
struct HighlightCache {
    document_id: DocumentId,
    document_version: i32,
    theme_name: String,
    language_id: Option<String>,
    highlights: Arc<[EditorHighlight]>,
}

impl HighlightCache {
    fn matches(&self, document: &Document, theme: &HelixTheme) -> bool {
        self.document_id == document.id()
            && self.document_version == document.version()
            && self.theme_name == theme.name()
            && self.language_id.as_deref()
                == document
                    .language_config()
                    .map(|configuration| configuration.language_id.as_str())
    }
}

/// Helix state shared by session setup, input dispatch, and frame rendering.
pub struct HelixSession {
    editor: Editor,
    input: Compositor,
    jobs: Jobs,
    lsp_progress: LspProgressMap,
    highlight_cache: Option<HighlightCache>,
    source_root: PathBuf,
}

impl HelixSession {
    pub fn new(path: Option<&Path>) -> anyhow::Result<Self> {
        // Directly launched binaries have neither cargo's manifest directory nor
        // a packaged runtime beside the executable; find the workspace runtime
        // so tree-sitter grammars and queries load.
        if std::env::var_os("HELIX_RUNTIME").is_none()
            && let Ok(executable) = std::env::current_exe()
            && let Some(runtime) = executable
                .ancestors()
                .map(|ancestor| ancestor.join("runtime"))
                .find(|runtime| runtime.join("grammars").is_dir())
        {
            // TODO: Audit that the environment access only happens in single-threaded code.
            unsafe { std::env::set_var("HELIX_RUNTIME", runtime) };
        }

        helix_loader::initialize_config_file(None);

        let loaded = match Config::load_default() {
            Ok(config) => config,
            Err(ConfigLoadError::Error(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                Config::default()
            }
            Err(error) => anyhow::bail!("Failed to load Helix configuration: {error}"),
        };

        let trust = WorkspaceTrust::new((&loaded.editor.workspace_trust).into());
        let config = Arc::new(ArcSwap::from_pointee(loaded));
        let handlers = helix_term::handlers::setup(config.clone());

        let mut theme_dirs = vec![helix_loader::config_dir()];
        theme_dirs.extend(helix_loader::runtime_dirs().iter().cloned());
        let theme_loader = Arc::new(theme::Loader::new(&theme_dirs));
        let selected_theme = match &config.load().theme {
            Some(selected) => theme_loader.load(selected.choose(None))?,
            None => theme_loader.default_theme(true),
        };

        let languages = helix_core::config::user_lang_config(&trust)?;
        let syntax = syntax::Loader::new(languages)?;
        let area = Rect::new(0, 0, 120, 40);
        let mut editor = Editor::new(
            area,
            theme_loader,
            Arc::new(ArcSwap::from_pointee(syntax)),
            Arc::new(Map::new(config.clone(), |config: &Config| &config.editor)),
            handlers,
            trust,
        );
        editor.set_theme(selected_theme)?;

        // Jobs must exist before opening the file because language server
        // startup depends on the global job queue.
        let jobs = Jobs::new();

        match path {
            Some(path) => {
                editor.open(path, Action::VerticalSplit)?;
            }
            None => {
                editor.new_file(Action::VerticalSplit);
            }
        }

        let mut input = Compositor::new(area);
        input.push(Box::new(EditorView::new(Keymaps::new(Box::new(Map::new(
            config,
            |config: &Config| &config.keys,
        ))))));

        let source_root = path
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        Ok(Self {
            editor,
            input,
            jobs,
            lsp_progress: LspProgressMap::new(),
            highlight_cache: None,
            source_root,
        })
    }

    fn active_document(&mut self) -> (helix_view::ViewId, &mut helix_view::Document) {
        let view_id = self.editor.tree.focus;
        let doc_id = self.editor.tree.get(view_id).doc;
        let doc = self.editor.document_mut(doc_id).unwrap();
        (view_id, doc)
    }

    pub fn key_code(key: &Key) -> Option<KeyCode> {
        Some(match key.name.as_str() {
            "escape" => KeyCode::Esc,
            "enter" => KeyCode::Enter,
            "backspace" => KeyCode::Backspace,
            "delete" => KeyCode::Delete,
            "insert" => KeyCode::Insert,
            "tab" => KeyCode::Tab,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "page_up" => KeyCode::PageUp,
            "page_down" => KeyCode::PageDown,
            "space" => KeyCode::Char(' '),
            name => {
                if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                    KeyCode::F(number)
                } else {
                    let text = key.text.as_deref().unwrap_or(name);
                    let mut chars = text.chars();
                    let character = chars.next()?;
                    if chars.next().is_some() {
                        return None;
                    }
                    KeyCode::Char(character)
                }
            }
        })
    }

    fn snapshot_frame(&mut self) -> anyhow::Result<EditorSnapshot> {
        let normal_area = self.input.size();
        let modal_open = self.input.layer_count() > 1
            || self.editor.autoinfo.is_some()
            || self
                .input
                .find::<EditorView>()
                .is_some_and(|view| view.has_completion());
        let prompt_open = self.input.find::<Prompt>().is_some();
        let use_bufferline = {
            let config = self.editor.config();
            match config.bufferline {
                BufferLine::Always => true,
                BufferLine::Multiple if self.editor.documents.len() > 1 => true,
                _ => false,
            }
        };
        let jump_labels = {
            let view = self.editor.tree.get(self.editor.tree.focus);
            self.editor
                .document(view.doc)
                .is_some_and(|doc| doc.has_jump_labels(view.id))
        };
        let fallback = modal_open || prompt_open || use_bufferline || jump_labels;

        let mut buffer = Buffer::empty(normal_area);
        self.input.render(
            normal_area,
            &mut buffer,
            &mut InputContext {
                editor: &mut self.editor,
                jobs: &mut self.jobs,
                scroll: None,
            },
        );
        let (cursor, cursor_kind) = self.input.cursor(normal_area, &self.editor);
        self.editor.cursor_cache.reset();
        if let Some(cursor) = cursor {
            apply_cursor(&mut buffer, cursor, cursor_kind);
        }

        let rows = AnsiWriter::rows(&buffer)?;
        let columns = normal_area.width as u32;
        let main_height = TerminalLayout::new(normal_area.height)
            .map_or(normal_area.height.saturating_sub(2) as usize, |layout| {
                layout.main_region_rows(prompt_open) as usize
            });
        let dock_rows = rows[main_height.min(rows.len())..].to_vec();
        if fallback {
            let end = main_height.min(rows.len());
            return Ok(EditorSnapshot {
                columns,
                dock_rows,
                main: SnapshotMain::Fallback {
                    rows: rows[..end].to_vec(),
                    modal_open,
                },
            });
        }

        let loader = self.editor.syn_loader.load();
        let (text, selection, gutter_labels, gutter_width, parent_width, diagnostics, highlights) = {
            let view = self.editor.tree.get(self.editor.tree.focus);
            let doc = self
                .editor
                .document(view.doc)
                .expect("current view has a document");
            let text = doc.text().clone();
            let selection = doc.selection(view.id).clone();
            let inner = view.inner_area(doc);
            let gutter_width = inner.x;
            let parent_width = inner.width;
            let linenr_trailing = view
                .gutters
                .layout
                .iter()
                .rev()
                .take_while(|gutter| !matches!(gutter, GutterType::LineNumbers))
                .count() as u16;
            let line_count = text.len_lines();
            let mut line_numbers =
                GutterType::LineNumbers.style(&self.editor, doc, view, &self.editor.theme, true);
            let gutter_labels =
                build_gutter_labels(line_count, gutter_width, linenr_trailing, &mut line_numbers);
            let diagnostics: Vec<EditorDiagnostic> = doc
                .diagnostics()
                .iter()
                .map(|diagnostic| EditorDiagnostic {
                    range: diagnostic.range.start..diagnostic.range.end,
                    severity: match diagnostic.severity() {
                        Severity::Error => DiagnosticSeverity::Error,
                        Severity::Warning => DiagnosticSeverity::Warning,
                        Severity::Info => DiagnosticSeverity::Info,
                        Severity::Hint => DiagnosticSeverity::Hint,
                    },
                })
                .collect();
            let highlights = match self.highlight_cache.as_ref() {
                Some(cache) if cache.matches(doc, &self.editor.theme) => {
                    Arc::clone(&cache.highlights)
                }
                _ => {
                    let highlights: Arc<[EditorHighlight]> =
                        document_highlights(doc, &self.editor.theme, &loader).into();
                    self.highlight_cache = Some(HighlightCache {
                        document_id: doc.id(),
                        document_version: doc.version(),
                        theme_name: self.editor.theme.name().to_string(),
                        language_id: doc
                            .language_config()
                            .map(|configuration| configuration.language_id.clone()),
                        highlights: Arc::clone(&highlights),
                    });
                    highlights
                }
            };
            (
                text,
                selection,
                gutter_labels,
                gutter_width,
                parent_width,
                diagnostics,
                highlights,
            )
        };

        Ok(EditorSnapshot {
            columns,
            dock_rows,
            main: SnapshotMain::Content(EditorContent {
                text,
                selection,
                gutter_labels,
                gutter_width,
                parent_width,
                main_height,
                diagnostics,
                highlights,
            }),
        })
    }
}

impl EditorHost for HelixSession {
    fn current_rope(&self) -> Rope {
        let view = self.editor.tree.get(self.editor.tree.focus);
        let document = self
            .editor
            .document(view.doc)
            .expect("current view has a document");
        document.text().clone()
    }

    fn current_cursor(&self) -> usize {
        let view = self.editor.tree.get(self.editor.tree.focus);
        let doc = self.editor.document(view.doc).unwrap();
        doc.selection(view.id)
            .primary()
            .cursor(doc.text().slice(..))
    }

    fn select(&mut self, position: usize) {
        let (view_id, doc) = self.active_document();
        let position = position.min(doc.text().len_chars());

        doc.set_selection(view_id, Selection::point(position));
    }

    fn apply_utf16_edit(&mut self, segment_start: usize, segment_utf16_len: usize, edit: &Edit) {
        if edit.len != segment_utf16_len {
            return;
        }

        let (view_id, doc) = self.active_document();
        let text = doc.text().slice(..);
        let segment_start = segment_start.min(text.len_chars());
        let segment_utf16_start = text.char_to_utf16_cu(segment_start);
        let from_utf16 = edit.from.min(segment_utf16_len);
        let to_utf16 = edit.to.max(from_utf16).min(segment_utf16_len);
        let cursor_utf16 = edit.cursor.min(segment_utf16_len);
        let max_utf16 = text.len_utf16_cu();
        let from = text.utf16_cu_to_char((segment_utf16_start + from_utf16).min(max_utf16));
        let to = text.utf16_cu_to_char((segment_utf16_start + to_utf16).min(max_utf16));
        let cursor = text.utf16_cu_to_char((segment_utf16_start + cursor_utf16).min(max_utf16));

        if from == to && edit.text.is_empty() {
            doc.set_selection(view_id, Selection::point(cursor));
        } else {
            let transaction = Transaction::change(
                doc.text(),
                std::iter::once((from, to, Some(edit.text.clone().into()))),
            )
            .with_selection(Selection::point(cursor));
            doc.apply(&transaction, view_id);
        }

        self.editor.ensure_cursor_in_view(view_id);
    }

    fn dispatch_key(&mut self, key: &Key) {
        if key.name == "paste" {
            self.dispatch_event(Event::Paste(key.text.clone().unwrap_or_default()));
            return;
        }

        let Some(code) = Self::key_code(key) else {
            return;
        };

        let mut modifiers = KeyModifiers::empty();
        if key.ctrl {
            modifiers |= KeyModifiers::CONTROL;
        }
        if key.alt {
            modifiers |= KeyModifiers::ALT;
        }
        if key.meta {
            modifiers |= KeyModifiers::SUPER;
        }
        if key.shift && !matches!(code, KeyCode::Char(_)) {
            modifiers |= KeyModifiers::SHIFT;
        }

        self.dispatch_event(Event::Key(KeyEvent { code, modifiers }));
    }

    fn should_close(&self) -> bool {
        self.editor.should_close()
    }

    fn resize(&mut self, columns: u32) {
        let surface_rows = crossterm::terminal::size()
            .map(|(_, rows)| rows)
            .unwrap_or(40);
        let terminal_rows = TerminalLayout::terminal_rows(surface_rows);
        let area = Rect::new(
            0,
            0,
            columns.max(1).clamp(1, u16::MAX as u32) as u16,
            terminal_rows,
        );

        self.editor.resize(area);
        self.input.resize(area);
    }

    fn handle_callbacks(&mut self) -> bool {
        let mut changed = false;
        loop {
            let mut progressed = false;

            while let Ok(callback) = self.jobs.callbacks.try_recv() {
                progressed = true;
                if let Some(job) =
                    self.jobs
                        .handle_callback(&mut self.editor, &mut self.input, Ok(Some(callback)))
                {
                    self.jobs.add(job);
                }
            }

            while let Some((server_id, call)) = self
                .editor
                .language_servers
                .incoming
                .next()
                .now_or_never()
                .flatten()
            {
                progressed = true;
                helix_lsp::block_on(helix_term::lsp_messages::handle_language_server_message(
                    &mut self.editor,
                    &mut self.input,
                    &mut self.jobs,
                    &mut self.lsp_progress,
                    call,
                    server_id,
                ));
            }

            if !progressed {
                break;
            }
            changed = true;
        }

        while let Ok(message) = self.jobs.status_messages.try_recv() {
            changed = true;
            let severity = match message.severity {
                helix_event::status::Severity::Hint => Severity::Hint,
                helix_event::status::Severity::Info => Severity::Info,
                helix_event::status::Severity::Warning => Severity::Warning,
                helix_event::status::Severity::Error => Severity::Error,
            };
            self.editor.status_msg = Some((message.message, severity));
        }

        changed
    }

    fn mode(&self) -> Mode {
        self.editor.mode()
    }

    fn source_root(&self) -> PathBuf {
        self.source_root.clone()
    }

    fn theme(&self, dark: bool) -> Theme {
        editor_theme(&self.editor, dark)
    }

    fn snapshot(&mut self) -> anyhow::Result<EditorSnapshot> {
        self.snapshot_frame()
    }
}

impl HelixSession {
    fn dispatch_event(&mut self, event: Event) {
        self.input.handle_event(
            &event,
            &mut InputContext {
                editor: &mut self.editor,
                jobs: &mut self.jobs,
                scroll: None,
            },
        );
    }
}

fn build_gutter_labels(
    line_count: usize,
    gutter_width: u16,
    trailing: u16,
    line_numbers: &mut helix_view::gutter::GutterFn<'_>,
) -> Vec<String> {
    (0..line_count)
        .map(|line| {
            let mut label = String::new();
            let _ = line_numbers(line, false, true, &mut label);
            let label_width = label.chars().count() as u16;
            let x = TerminalLayout::line_number_x(gutter_width, trailing, label_width);
            let mut padded = " ".repeat(x as usize);
            padded.push_str(&label);
            let width = padded.chars().count();
            if width < gutter_width as usize {
                padded.push_str(&" ".repeat(gutter_width as usize - width));
            }

            padded
        })
        .collect()
}

fn editor_theme(editor: &Editor, dark: bool) -> Theme {
    let background = background_rgba(editor, dark);
    let text = theme_fg(editor, &["ui.text"], Theme::contrast_text(background));
    let gutter = theme_fg(
        editor,
        &["ui.linenr"],
        rgba(
            if dark { 0x7a } else { 0x66 },
            if dark { 0x7a } else { 0x66 },
            if dark { 0x7a } else { 0x66 },
        ),
    );
    let mode = editor.mode();
    let (primary_fg, primary_bg, primary_reversed) = cursor_scope(editor, mode, true);
    let (cursor_primary_fg, cursor_primary_bg) =
        Theme::resolve_cursor(primary_fg, primary_bg, primary_reversed, text, background);
    let (secondary_fg, secondary_bg, secondary_reversed) = cursor_scope(editor, mode, false);
    let (cursor_secondary_fg, cursor_secondary_bg) = Theme::resolve_cursor(
        secondary_fg,
        secondary_bg,
        secondary_reversed,
        text,
        background,
    );
    let selection_primary = theme_bg(editor, &["ui.selection.primary", "ui.selection"]);
    let selection = theme_bg(editor, &["ui.selection"]);
    let (selection_primary, selection) =
        Theme::resolve_selections(selection_primary, selection, dark);
    let comment = theme_fg(editor, &["comment"], gutter);
    let markup_italic_fg = editor
        .theme
        .try_get("markup.italic")
        .and_then(|style| style.fg.and_then(color_rgba));
    let markup_bold_fg = editor
        .theme
        .try_get("markup.bold")
        .and_then(|style| style.fg.and_then(color_rgba));

    let syntax = [
        (SyntaxToken::Plain, text),
        (SyntaxToken::Comment, comment),
        (
            SyntaxToken::Doc,
            theme_fg(editor, &["comment.doc", "comment"], comment),
        ),
        (
            SyntaxToken::Keyword,
            theme_fg(editor, &["keyword"], rgba(0xdb, 0xbf, 0xef)),
        ),
        (SyntaxToken::Function, theme_fg(editor, &["function"], text)),
        (
            SyntaxToken::Macro,
            theme_fg(editor, &["function.macro", "function"], text),
        ),
        (SyntaxToken::Variable, theme_fg(editor, &["variable"], text)),
        (
            SyntaxToken::Property,
            theme_fg(editor, &["variable.other.member", "variable"], text),
        ),
        (
            SyntaxToken::String,
            theme_fg(editor, &["string"], rgba(0xcc, 0xcc, 0xcc)),
        ),
        (
            SyntaxToken::Escape,
            theme_fg(
                editor,
                &["constant.character.escape", "string"],
                rgba(0xcc, 0xcc, 0xcc),
            ),
        ),
        (
            SyntaxToken::Number,
            theme_fg(
                editor,
                &["constant.numeric", "constant"],
                rgba(0xe8, 0xdc, 0xa0),
            ),
        ),
        (SyntaxToken::Constant, theme_fg(editor, &["constant"], text)),
        (SyntaxToken::Type, theme_fg(editor, &["type"], text)),
        (
            SyntaxToken::Tag,
            theme_fg(editor, &["tag", "keyword"], rgba(0xdb, 0xbf, 0xef)),
        ),
        (
            SyntaxToken::Heading,
            theme_fg(
                editor,
                &["markup.heading", "keyword"],
                rgba(0xdb, 0xbf, 0xef),
            ),
        ),
        (
            SyntaxToken::Link,
            theme_fg(editor, &["markup.link.url", "function"], text),
        ),
        (
            SyntaxToken::Operator,
            theme_fg(editor, &["operator"], rgba(0xdb, 0xbf, 0xef)),
        ),
        (
            SyntaxToken::Punctuation,
            theme_fg(editor, &["punctuation"], text),
        ),
        (
            SyntaxToken::Inserted,
            theme_fg(editor, &["diff.plus"], rgba(0x35, 0xbf, 0x86)),
        ),
        (
            SyntaxToken::Deleted,
            theme_fg(editor, &["diff.minus"], rgba(0xf2, 0x2c, 0x86)),
        ),
        (
            SyntaxToken::Quote,
            theme_fg(editor, &["markup.quote"], text),
        ),
        (SyntaxToken::List, theme_fg(editor, &["markup.list"], text)),
    ];

    Theme {
        dark,
        background,
        text,
        gutter,
        cursor_primary_fg,
        cursor_primary_bg,
        cursor_secondary_fg,
        cursor_secondary_bg,
        selection_primary,
        selection,
        syntax,
        markup_italic_fg,
        markup_bold_fg,
        diagnostic_error: diagnostic_color(
            editor,
            "diagnostic.error",
            &["error"],
            rgba(0xe8, 0x24, 0x24),
        ),
        diagnostic_warning: diagnostic_color(
            editor,
            "diagnostic.warning",
            &["warning"],
            rgba(0xff, 0x9e, 0x3b),
        ),
        diagnostic_info: diagnostic_color(
            editor,
            "diagnostic.info",
            &["info"],
            rgba(0x65, 0x85, 0x94),
        ),
        diagnostic_hint: diagnostic_color(
            editor,
            "diagnostic.hint",
            &["hint"],
            rgba(0x6a, 0x95, 0x89),
        ),
    }
}

fn background_rgba(editor: &Editor, dark: bool) -> [f32; 4] {
    editor
        .theme
        .get("ui.background")
        .bg
        .and_then(color_rgba)
        .unwrap_or(if dark {
            [0.0, 0.0, 0.0, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        })
}

fn color_rgba(color: Color) -> Option<[f32; 4]> {
    let rgb = match color {
        Color::Rgb(red, green, blue) => [red, green, blue],
        Color::Black => [0, 0, 0],
        Color::Red => [205, 0, 0],
        Color::Green => [0, 205, 0],
        Color::Yellow => [205, 205, 0],
        Color::Blue => [0, 0, 238],
        Color::Magenta => [205, 0, 205],
        Color::Cyan => [0, 205, 205],
        Color::Gray => [128, 128, 128],
        Color::LightRed => [255, 0, 0],
        Color::LightGreen => [0, 255, 0],
        Color::LightBlue => [0, 0, 255],
        Color::LightYellow => [255, 255, 0],
        Color::LightMagenta => [255, 0, 255],
        Color::LightCyan => [0, 255, 255],
        Color::LightGray => [192, 192, 192],
        Color::White => [255, 255, 255],
        Color::Reset | Color::Indexed(_) => return None,
    };
    Some([
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
        1.0,
    ])
}

fn theme_fg(editor: &Editor, scopes: &[&str], fallback: [f32; 4]) -> [f32; 4] {
    scopes
        .iter()
        .find_map(|scope| editor.theme.get(scope).fg.and_then(color_rgba))
        .unwrap_or(fallback)
}

fn theme_bg(editor: &Editor, scopes: &[&str]) -> Option<[f32; 4]> {
    scopes
        .iter()
        .find_map(|scope| editor.theme.get(scope).bg.and_then(color_rgba))
}

fn diagnostic_color(
    editor: &Editor,
    diagnostic_scope: &str,
    fallback_scopes: &[&str],
    fallback: [f32; 4],
) -> [f32; 4] {
    editor
        .theme
        .try_get(diagnostic_scope)
        .and_then(|style| style.underline_color.or(style.fg))
        .and_then(color_rgba)
        .unwrap_or_else(|| theme_fg(editor, fallback_scopes, fallback))
}

/// Collects non-overlapping tree-sitter syntax spans for one document revision.
fn document_highlights(
    document: &Document,
    theme: &HelixTheme,
    loader: &syntax::Loader,
) -> Vec<EditorHighlight> {
    let Some(syntax) = document.syntax() else {
        return Vec::new();
    };

    let text = document.text().slice(..);
    let len_bytes = text.len_bytes() as u32;
    if len_bytes == 0 {
        return Vec::new();
    }

    let mut highlighter = syntax.highlighter(text, loader, 0..len_bytes);
    let mut stack: Vec<syntax::Highlight> = Vec::new();
    let mut current = HighlightStyle::default();
    let mut span_start = 0u32;
    let mut highlights = Vec::new();

    loop {
        let next = highlighter.next_event_offset();
        if next == u32::MAX {
            break;
        }

        let next = next.min(len_bytes);
        if next > span_start {
            push_highlight_span(&mut highlights, text, span_start..next, current);
            span_start = next;
        }

        let (event, active) = highlighter.advance();
        if matches!(event, syntax::HighlightEvent::Refresh) {
            stack.clear();
        }
        stack.extend(active);
        current = resolved_highlight_style(&stack, theme);

        if span_start >= len_bytes {
            break;
        }
    }

    if span_start < len_bytes {
        push_highlight_span(&mut highlights, text, span_start..len_bytes, current);
    }

    highlights
}

fn push_highlight_span(
    spans: &mut Vec<EditorHighlight>,
    text: helix_core::RopeSlice<'_>,
    byte_range: std::ops::Range<u32>,
    style: HighlightStyle,
) {
    if style == HighlightStyle::default() {
        return;
    }

    let start = text.byte_to_char(byte_range.start as usize);
    let end = text.byte_to_char(byte_range.end as usize);
    if start >= end {
        return;
    }

    spans.push(EditorHighlight {
        range: start..end,
        style,
    });
}

fn resolved_highlight_style(stack: &[syntax::Highlight], theme: &HelixTheme) -> HighlightStyle {
    let mut style = HighlightStyle::default();

    for highlight in stack {
        let scope = theme.scope(*highlight);
        let highlight_style = theme.highlight(*highlight);
        let mut parts = scope.split('.');
        let syntax = match parts.next() {
            Some("markup") => match parts.next() {
                Some("quote") => Some(SyntaxToken::Quote),
                Some("heading") => Some(SyntaxToken::Heading),
                Some("list") => Some(SyntaxToken::List),
                Some("raw") => Some(SyntaxToken::String),
                Some("link") => Some(SyntaxToken::Link),
                _ => None,
            },
            Some("comment") => Some(SyntaxToken::Comment),
            Some("keyword") => Some(SyntaxToken::Keyword),
            Some("operator") => Some(SyntaxToken::Operator),
            Some("function") => Some(SyntaxToken::Function),
            Some("macro") => Some(SyntaxToken::Macro),
            Some("variable") => Some(SyntaxToken::Variable),
            Some("property") | Some("attribute") => Some(SyntaxToken::Property),
            Some("string") => Some(SyntaxToken::String),
            Some("constant") => match parts.next() {
                Some("character") => match parts.next() {
                    Some("escape") => Some(SyntaxToken::Escape),
                    _ => Some(SyntaxToken::Constant),
                },
                Some("numeric") => Some(SyntaxToken::Number),
                _ => Some(SyntaxToken::Constant),
            },
            Some("special") => Some(SyntaxToken::Constant),
            Some("type") | Some("constructor") | Some("namespace") => Some(SyntaxToken::Type),
            Some("tag") | Some("label") => Some(SyntaxToken::Tag),
            Some("punctuation") => Some(SyntaxToken::Punctuation),
            Some("diff") => match parts.next() {
                Some("plus") => Some(SyntaxToken::Inserted),
                Some("minus") => Some(SyntaxToken::Deleted),
                _ => None,
            },
            _ => None,
        };

        if let Some(syntax) = syntax {
            style.syntax = syntax;
        }
        if highlight_style.add_modifier.contains(Modifier::ITALIC) {
            style.text_style = style.text_style.with_italic(true);
        }
        if highlight_style.sub_modifier.contains(Modifier::ITALIC) {
            style.text_style = style.text_style.with_italic(false);
        }
        if highlight_style.add_modifier.contains(Modifier::BOLD) {
            style.text_style = style.text_style.with_bold(true);
        }
        if highlight_style.sub_modifier.contains(Modifier::BOLD) {
            style.text_style = style.text_style.with_bold(false);
        }
    }

    style
}

fn cursor_scope(
    editor: &Editor,
    mode: Mode,
    primary: bool,
) -> (Option<[f32; 4]>, Option<[f32; 4]>, bool) {
    let scope = if primary {
        format!("ui.cursor.primary.{mode}")
    } else {
        format!("ui.cursor.{mode}")
    };
    let style = editor.theme.try_get(&scope).unwrap_or_default();
    (
        style.fg.and_then(color_rgba),
        style.bg.and_then(color_rgba),
        style.add_modifier.contains(Modifier::REVERSED),
    )
}

#[cfg(test)]
#[path = "../../tests/adapters/helix.rs"]
mod tests;

fn rgba(red: u8, green: u8, blue: u8) -> [f32; 4] {
    [
        red as f32 / 255.0,
        green as f32 / 255.0,
        blue as f32 / 255.0,
        1.0,
    ]
}
