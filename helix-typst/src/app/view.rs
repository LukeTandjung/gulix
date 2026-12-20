//! Preview frame layout and Tern node construction.

use std::{collections::BTreeMap, ops::Range};

use helix_core::{
    graphemes::{next_grapheme_boundary, prev_grapheme_boundary},
    RopeSlice, Selection,
};
use helix_view::document::Mode;
use tern_sdk::ui::{self, Bound, Decor, Extent, Node, View};

use crate::{
    core::{CaretShape, FragmentId, FragmentKind, Msg, SyntaxToken},
    ports::{
        DiagnosticSeverity, EditorContent, EditorDiagnostic, EditorHighlight, EditorSnapshot,
        RenderedFragment, SnapshotMain, SurfaceCapabilities, TextStyle,
    },
};

use super::document::{DocumentPreview, Presentation};

/// One rendered fragment supplied to the editor content builder.
#[derive(Clone, Debug)]
pub struct Preview {
    pub id: FragmentId,
    pub kind: FragmentKind,
    pub rendered: RenderedFragment,
    pub range: Range<usize>,
    pub blob: String,
}

/// Mapping from a Tern editor node to a source range for focus and edit routing.
#[derive(Clone, Debug)]
pub struct EditorSegmentInfo {
    pub index: usize,
    pub node_id: String,
    pub start_char: usize,
    pub utf16_len: usize,
}

/// One frame ready for rendering plus editor routing metadata.
pub struct BuiltFrame {
    pub view: View<Msg>,
    pub segments: Vec<EditorSegmentInfo>,
    pub cursor_node: Option<String>,
}

struct BuiltView {
    rows: Vec<Node<Msg>>,
    segments: Vec<EditorSegmentInfo>,
    cursor_node: Option<String>,
}

/// Maps a Helix mode to the caret shape drawn for the primary selection.
pub fn caret_shape(mode: Mode) -> CaretShape {
    match mode {
        Mode::Insert => CaretShape::Bar,
        Mode::Normal | Mode::Select => CaretShape::Block,
    }
}

/// Builds the complete frame from an editor snapshot and prepared previews.
pub fn frame_model(
    snapshot: EditorSnapshot,
    mode: Mode,
    caret: CaretShape,
    caps: SurfaceCapabilities,
    previews: Vec<Preview>,
) -> BuiltFrame {
    let EditorSnapshot {
        columns,
        dock_rows,
        main,
    } = snapshot;
    let (children, segments, cursor_node) = match main {
        SnapshotMain::Fallback { rows, modal_open } => {
            let children = rows
                .iter()
                .map(|source| {
                    let row = ui::rows(vec![source.clone()]).cols(columns);
                    if modal_open {
                        row.on_click(Msg::Deactivate).into()
                    } else {
                        row.into()
                    }
                })
                .collect();
            (children, Vec::new(), None)
        }
        SnapshotMain::Content(content) => {
            let cell_height_px = if caps.cell_height > 0.0 {
                caps.cell_height
            } else {
                16.0
            };
            let built = build_view(content, previews, mode, caret, cell_height_px);
            (built.rows, built.segments, built.cursor_node)
        }
    };

    BuiltFrame {
        view: compose_view(children, dock_rows, columns),
        segments,
        cursor_node,
    }
}

/// Collects rendered fragments that should appear as previews, skipping the active one.
pub fn collect_previews(
    document: &mut DocumentPreview,
    active: Option<FragmentId>,
) -> Vec<Preview> {
    let mut previews = Vec::new();
    let Some(presentations) = document.presentations(active) else {
        return previews;
    };
    for (id, presentation) in presentations {
        if active == Some(id) {
            continue;
        }

        let Presentation::Rendered {
            kind,
            rendered,
            range,
        } = presentation
        else {
            continue;
        };
        if range.end <= range.start {
            continue;
        }

        previews.push(Preview {
            id,
            kind,
            rendered: rendered.clone(),
            range: range.clone(),
            blob: String::new(),
        });
    }

    previews
}

fn compose_view(children: Vec<Node<Msg>>, dock_rows: Vec<String>, columns: u32) -> View<Msg> {
    let dock = ui::col().role("gulix-dock").children(
        dock_rows
            .iter()
            .map(|row| {
                Node::from(
                    ui::ansi(row.clone())
                        .cols(columns)
                        .min(Bound::wh(Extent::Ch(columns as f64), Extent::Lines(1.0)))
                        .max(Bound::wh(Extent::Ch(columns as f64), Extent::Lines(1.0)))
                        .grow(0.0)
                        .shrink(0.0)
                        .on_click(Msg::Deactivate),
                )
            })
            .chain(std::iter::once(Node::from(
                ui::col()
                    .min(Bound::h(Extent::Lines(1.0)))
                    .max(Bound::h(Extent::Lines(1.0)))
                    .grow(0.0)
                    .shrink(0.0)
                    .basis(ui::Basis::Content),
            ))),
    );

    View::new()
        .main(
            ui::col().child(
                ui::col()
                    .key("content")
                    .gap(ui::Gap::None)
                    .min(Bound::h(Extent::Fraction(1.0)))
                    .grow(1.0)
                    .children(children),
            ),
        )
        .dock(dock)
}

struct BlockPlacement {
    index: usize,
    start_line: usize,
    end_line: usize,
}

struct InlinePlacement {
    index: usize,
    range: Range<usize>,
}

#[derive(Clone, Copy)]
enum SpanKind {
    PrimarySelection,
    SecondarySelection,
    PrimaryCursor,
    SecondaryCursor,
}

struct SelectionSpan {
    from: usize,
    to: usize,
    kind: SpanKind,
}

struct ViewBuilder<'a> {
    text: RopeSlice<'a>,
    gutter_labels: &'a [String],
    gutter_width: u16,
    parent_width: u16,
    max_lines: u32,
    cell_height_px: f64,
    cursor: usize,
    cursor_line: usize,
    selection: &'a Selection,
    caret: CaretShape,
    mode: Mode,
    previews: Vec<Option<Preview>>,
    diagnostics: &'a [EditorDiagnostic],
    highlights: &'a [EditorHighlight],
    rows: Vec<Node<Msg>>,
    segments: Vec<EditorSegmentInfo>,
    cursor_node: Option<String>,
}

/// Builds editable rows, block preview rows, and inline rows for one frame.
fn build_view(
    content: EditorContent,
    previews: Vec<Preview>,
    mode: Mode,
    caret: CaretShape,
    cell_height_px: f64,
) -> BuiltView {
    let text = content.text.slice(..);
    let selection = &content.selection;
    let cursor = selection.primary().cursor(text);
    let cursor_line = text.char_to_line(cursor.min(text.len_chars()));
    let slots: Vec<Option<Preview>> = previews.into_iter().map(Some).collect();
    let blocks = block_placements(text, &slots);
    let inline = inline_placements(text, &slots, &blocks);
    let mut builder = ViewBuilder {
        text,
        gutter_labels: &content.gutter_labels,
        gutter_width: content.gutter_width,
        parent_width: content.parent_width,
        max_lines: content.main_height.max(1) as u32,
        cell_height_px,
        cursor,
        cursor_line,
        selection,
        caret,
        mode,
        previews: slots,
        diagnostics: &content.diagnostics,
        highlights: content.highlights.as_ref(),
        rows: Vec::new(),
        segments: Vec::new(),
        cursor_node: None,
    };

    let line_count = text.len_lines();
    let mut line = 0;
    let mut block_index = 0;
    let mut pending_start = None;
    while line < line_count {
        let next_block = blocks.get(block_index);

        if let Some(block) = next_block.filter(|block| block.start_line == line) {
            if let Some(start) = pending_start.take() {
                builder.push_plain_segment(start, line);
            }

            builder.push_block_preview(block);
            line = (block.end_line + 1).min(line_count);
            block_index += 1;
            continue;
        }

        if let Some(inlines) = inline.get(&line) {
            if let Some(start) = pending_start.take() {
                builder.push_plain_segment(start, line);
            }

            builder.push_inline_row(line, inlines);
            line += 1;
            continue;
        }

        pending_start.get_or_insert(line);
        line += 1;
    }

    if let Some(start) = pending_start {
        builder.push_plain_segment(start, line_count);
    }

    BuiltView {
        rows: builder.rows,
        segments: builder.segments,
        cursor_node: builder.cursor_node,
    }
}

impl ViewBuilder<'_> {
    fn push_plain_segment(&mut self, start_line: usize, end_line: usize) {
        if start_line >= end_line {
            return;
        }

        let start_char = self.text.line_to_char(start_line);
        let raw_end = self.text.line_to_char(end_line);
        let raw = self.text.slice(start_char..raw_end).to_string();
        let text = if end_line < self.text.len_lines() {
            trim_line_break(raw)
        } else {
            raw
        };
        let has_cursor = self.cursor_line >= start_line && self.cursor_line < end_line;
        let gutter = self
            .gutter_labels
            .get(start_line..end_line)
            .unwrap_or(&[])
            .to_vec();
        let key = format!("editor-{start_line}");
        let node_id = format!("main.content.{key}");
        let node = self.editor_node(
            start_char,
            text,
            key,
            node_id,
            false,
            Some(gutter),
            has_cursor,
        );
        self.rows.push(node);
    }

    fn push_inline_row(&mut self, line: usize, inlines: &[InlinePlacement]) {
        let line_start = self.text.line_to_char(line);
        let line_end = self.text.line_to_char(line + 1);
        let content = trim_line_break(self.text.slice(line_start..line_end).to_string());
        let content_end = line_start + content.chars().count();
        let label = self.gutter_labels.get(line).map_or("", String::as_str);
        let mut children = vec![gutter_text(label, "gulix-line-number", self.gutter_width)];
        let mut position = line_start;
        let mut row_height = 1.0_f64;

        for inline in inlines {
            let start = inline.range.start.clamp(line_start, content_end);
            let end = inline.range.end.clamp(start, content_end);
            if start > position {
                children.push(self.inline_editor_node(line, position, start, content_end));
            }

            let preview = self.previews[inline.index]
                .take()
                .expect("inline preview is placed once");
            let (width_px, height_px) = image_size(&preview.rendered);
            let height_lines = height_px / self.cell_height_px.max(1.0);
            row_height = row_height.max(height_lines);
            children.push(
                ui::image::<Msg>()
                    .key(format!("fragment-{}", preview.id.0))
                    .blob(preview.blob)
                    .w(width_px)
                    .h(height_px)
                    .min(Bound::h(Extent::Lines(height_lines)))
                    .max(Bound::h(Extent::Lines(height_lines)))
                    .grow(0.0)
                    .shrink(0.0)
                    .basis(ui::Basis::Content)
                    .alt("Inline math. Click to edit its source.")
                    .on_click(Msg::Reveal(preview.id))
                    .into(),
            );
            position = end;
        }

        if position < content_end {
            children.push(self.inline_editor_node(line, position, content_end, content_end));
        }

        self.rows.push(
            ui::row::<Msg>()
                .key(format!("inline-line-{line}"))
                .role("gulix-inline-line")
                .gap(ui::Gap::None)
                .align(ui::Align::Baseline)
                .min(Bound::h(Extent::Lines(row_height)))
                .children(children)
                .into(),
        );
    }

    fn inline_editor_node(
        &mut self,
        line: usize,
        start_char: usize,
        end_char: usize,
        content_end: usize,
    ) -> Node<Msg> {
        let text = self.text.slice(start_char..end_char).to_string();
        let has_cursor = self.cursor_line == line
            && ((self.cursor >= start_char && self.cursor < end_char)
                || (self.cursor == end_char && end_char == content_end));
        let key = format!("inline-{line}-{start_char}");
        let node_id = format!("main.content.inline-line-{line}.{key}");
        self.editor_node(start_char, text, key, node_id, true, None, has_cursor)
    }

    fn editor_node(
        &mut self,
        start_char: usize,
        text: String,
        key: String,
        node_id: String,
        inline: bool,
        gutter: Option<Vec<String>>,
        has_cursor: bool,
    ) -> Node<Msg> {
        let content_len = text.chars().count();
        let local_char = if has_cursor {
            self.cursor.saturating_sub(start_char).min(content_len)
        } else {
            0
        };
        let cursor_local = self.text.char_to_utf16_cu(start_char + local_char)
            - self.text.char_to_utf16_cu(start_char);
        let index = self.segments.len();
        let utf16_len: usize = text.chars().map(char::len_utf16).sum();
        let end_char = start_char + content_len;
        let mut decor = Vec::new();
        for highlight in self.highlights {
            let Some((from, to)) = self.local_range(start_char, end_char, &highlight.range) else {
                continue;
            };
            let token = highlight_decor_token(highlight);
            if !token.is_empty() {
                decor.push(Decor {
                    from,
                    to,
                    s: token,
                    fx: None,
                });
            }
        }
        for diagnostic in self.diagnostics {
            let Some((from, to)) = self.local_range(start_char, end_char, &diagnostic.range) else {
                continue;
            };
            decor.push(Decor {
                from,
                to,
                s: diagnostic_decor_token(diagnostic.severity).to_string(),
                fx: None,
            });
        }
        decor.extend(
            self.selection_spans(start_char, end_char)
                .into_iter()
                .map(|span| Decor {
                    from: span.from,
                    to: span.to,
                    s: selection_token(span.kind).to_string(),
                    fx: None,
                }),
        );
        let base_role = if inline {
            "gulix-inline-editor"
        } else {
            "gulix-editor"
        };
        let role = match has_cursor.then_some(self.caret) {
            Some(shape) => format!("{base_role}-{}", caret_suffix(shape)),
            None => base_role.to_string(),
        };
        let mut editor = ui::editor::<Msg>()
            .key(key)
            .role(role)
            .text(text)
            .cursor(cursor_local)
            .prop("lang", "typst")
            .prop("highlight", false)
            .on_focus(Msg::Focus { segment: index })
            .on_edit(move |edit| Msg::Edit {
                segment: index,
                edit: edit.clone(),
            })
            .grow(0.0)
            .shrink(0.0);
        if let Some(gutter) = gutter {
            editor = editor.prop("gutter", gutter);
        }
        if !inline {
            editor = editor.max_lines(self.max_lines);
        }
        if !decor.is_empty() {
            editor = editor.prop("decor", decor);
        }
        if inline {
            editor = editor.prop("nowrap", true);
        }
        self.segments.push(EditorSegmentInfo {
            index,
            node_id: node_id.clone(),
            start_char,
            utf16_len,
        });
        if has_cursor && self.cursor_node.is_none() {
            self.cursor_node = Some(node_id);
        }
        editor.into()
    }

    fn push_block_preview(&mut self, block: &BlockPlacement) {
        let preview = self.previews[block.index]
            .take()
            .expect("block preview is placed once");
        let (width_px, height_px) = image_size(&preview.rendered);
        let centered = matches!(
            preview.kind,
            FragmentKind::DisplayMath | FragmentKind::Figure
        );

        let gutter_start = self
            .gutter_labels
            .get(block.start_line)
            .cloned()
            .unwrap_or_default();
        let gutter_end = (block.end_line != block.start_line).then(|| {
            self.gutter_labels
                .get(block.end_line)
                .cloned()
                .unwrap_or_default()
        });
        let image_key = format!("fragment-{}", preview.id.0);
        let image: Node<Msg> = ui::image()
            .key(image_key)
            .blob(preview.blob)
            .w(width_px)
            .h(height_px)
            .max(Bound::w(Extent::Ch(self.parent_width as f64)))
            .grow(0.0)
            .shrink(0.0)
            .basis(ui::Basis::Content)
            .alt("Typst block. Click to edit its source.")
            .on_click(Msg::Reveal(preview.id))
            .into();
        let mut gutter = ui::col::<Msg>()
            .min(Bound::wh(
                Extent::Ch(self.gutter_width as f64),
                Extent::Lines(height_px / self.cell_height_px.max(1.0)),
            ))
            .max(Bound::w(Extent::Ch(self.gutter_width as f64)))
            .justify(ui::Justify::Between)
            .grow(0.0)
            .shrink(0.0)
            .child(gutter_text(
                &gutter_start,
                "gulix-preview-gutter",
                self.gutter_width,
            ));
        if let Some(end) = &gutter_end {
            gutter = gutter.child(gutter_text(end, "gulix-preview-gutter", self.gutter_width));
        }

        let row = ui::row::<Msg>().child(gutter);
        let node: Node<Msg> = if centered {
            let column = ui::col::<Msg>()
                .align(ui::Align::Center)
                .min(Bound::w(Extent::Ch(self.parent_width as f64)))
                .child(image);
            row.child(column).into()
        } else {
            row.child(image).into()
        };
        self.rows.push(node);
    }

    fn local_range(
        &self,
        start_char: usize,
        end_char: usize,
        range: &Range<usize>,
    ) -> Option<(usize, usize)> {
        let from_char = range.start.max(start_char).min(end_char);
        let to_char = range.end.max(from_char).min(end_char);
        if from_char >= to_char {
            return None;
        }

        let base = self.text.char_to_utf16_cu(start_char);
        let from = self.text.char_to_utf16_cu(from_char) - base;
        let to = self.text.char_to_utf16_cu(to_char) - base;
        (from < to).then_some((from, to))
    }

    // Tern only maps built-in span tokens to CSS classes, so cursor cells and
    // selections reuse tokens that the editor stylesheet overrides.
    fn selection_spans(&self, start_char: usize, end_char: usize) -> Vec<SelectionSpan> {
        let base_utf16 = self.text.char_to_utf16_cu(start_char);
        let text = self.text;
        let text_len = text.len_chars();
        let utf16_len = text.char_to_utf16_cu(end_char) - base_utf16;
        let cursor_is_block = self.caret == CaretShape::Block;
        let primary_index = self.selection.primary_index();
        let mut spans = Vec::new();
        let mut push_span = |from_char: usize, to_char: usize, kind: SpanKind| {
            let from_char = from_char.max(start_char).min(end_char);
            let to_char = to_char.max(from_char).min(end_char);
            if from_char >= to_char {
                return;
            }

            let from = (text.char_to_utf16_cu(from_char) - base_utf16).min(utf16_len);
            let to = (text.char_to_utf16_cu(to_char) - base_utf16).min(utf16_len);
            if from < to {
                spans.push(SelectionSpan { from, to, kind });
            }
        };

        for (index, range) in self.selection.iter().enumerate() {
            let primary = index == primary_index;
            let (selection_kind, cursor_kind) = if primary {
                (SpanKind::PrimarySelection, SpanKind::PrimaryCursor)
            } else {
                (SpanKind::SecondarySelection, SpanKind::SecondaryCursor)
            };
            let range = range.min_width_1(text);
            if range.head > range.anchor {
                let cursor_start = prev_grapheme_boundary(text, range.head);
                let selection_end = if primary && !cursor_is_block && self.mode != Mode::Insert {
                    range.head
                } else {
                    cursor_start
                };
                if range.anchor < selection_end {
                    push_span(range.anchor, selection_end, selection_kind);
                }
                if cursor_start < range.head && (!primary || cursor_is_block) {
                    push_span(cursor_start, range.head, cursor_kind);
                }
            } else {
                let cursor_end = next_grapheme_boundary(text, range.head).min(text_len);
                if range.head < cursor_end && (!primary || cursor_is_block) {
                    push_span(range.head, cursor_end, cursor_kind);
                }
                let selection_start = if primary
                    && !cursor_is_block
                    && !(self.mode == Mode::Insert && cursor_end == range.anchor)
                {
                    range.head
                } else {
                    cursor_end
                };
                if selection_start < range.anchor {
                    push_span(selection_start, range.anchor, selection_kind);
                }
            }
        }

        spans
    }
}

fn block_placements(text: RopeSlice<'_>, previews: &[Option<Preview>]) -> Vec<BlockPlacement> {
    let len_chars = text.len_chars();
    if len_chars == 0 {
        return Vec::new();
    }

    let mut blocks: Vec<BlockPlacement> = previews
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| {
            let preview = slot.as_ref()?;
            if preview.kind == FragmentKind::InlineMath {
                return None;
            }
            let start = preview.range.start.min(len_chars);
            let end = preview.range.end.min(len_chars);
            if start >= end {
                return None;
            }

            Some(BlockPlacement {
                index,
                start_line: text.char_to_line(start),
                end_line: text.char_to_line(end - 1),
            })
        })
        .collect();
    blocks.sort_by_key(|block| (block.start_line, block.end_line));

    let mut filtered = Vec::with_capacity(blocks.len());
    let mut next_line = 0;
    for block in blocks {
        if block.start_line < next_line {
            continue;
        }

        next_line = block.end_line + 1;
        filtered.push(block);
    }

    filtered
}

fn inline_placements(
    text: RopeSlice<'_>,
    previews: &[Option<Preview>],
    blocks: &[BlockPlacement],
) -> BTreeMap<usize, Vec<InlinePlacement>> {
    let len_chars = text.len_chars();
    let mut by_line: BTreeMap<usize, Vec<InlinePlacement>> = BTreeMap::new();
    for (index, slot) in previews.iter().enumerate() {
        let Some(preview) = slot.as_ref() else {
            continue;
        };
        if preview.kind != FragmentKind::InlineMath {
            continue;
        }

        let start = preview.range.start.min(len_chars);
        let end = preview.range.end.min(len_chars);
        if start >= end {
            continue;
        }

        let start_line = text.char_to_line(start);
        let end_line = text.char_to_line(end - 1);
        if start_line != end_line
            || blocks
                .iter()
                .any(|block| start_line >= block.start_line && start_line <= block.end_line)
        {
            continue;
        }

        by_line
            .entry(start_line)
            .or_default()
            .push(InlinePlacement {
                index,
                range: start..end,
            });
    }

    for inline in by_line.values_mut() {
        inline.sort_by_key(|inline| inline.range.start);
    }

    by_line
}

fn gutter_text(label: &str, role: &'static str, width: u16) -> Node<Msg> {
    ui::text::<Msg>(label.to_string())
        .role(role)
        .min(Bound::wh(Extent::Ch(width as f64), Extent::Lines(1.0)))
        .max(Bound::w(Extent::Ch(width as f64)))
        .grow(0.0)
        .shrink(0.0)
        .into()
}

fn caret_suffix(shape: CaretShape) -> &'static str {
    match shape {
        CaretShape::Block => "block",
        CaretShape::Bar => "bar",
        CaretShape::Underline => "underline",
        CaretShape::Hidden => "hidden",
    }
}

fn selection_token(kind: SpanKind) -> &'static str {
    match kind {
        SpanKind::PrimarySelection => "mark",
        SpanKind::SecondarySelection => "ins",
        SpanKind::PrimaryCursor => "code",
        SpanKind::SecondaryCursor => "del",
    }
}

fn diagnostic_decor_token(severity: DiagnosticSeverity) -> &'static str {
    match severity {
        DiagnosticSeverity::Error => "typo error",
        DiagnosticSeverity::Warning => "typo warning",
        DiagnosticSeverity::Info => "typo dim",
        DiagnosticSeverity::Hint => "typo",
    }
}

fn highlight_decor_token(highlight: &EditorHighlight) -> String {
    let mut token = String::new();
    let mut push = |part: &str| {
        if part.is_empty() {
            return;
        }
        if !token.is_empty() {
            token.push(' ');
        }
        token.push_str(part);
    };

    push(syntax_decor_token(highlight.style.syntax));
    match highlight.style.text_style {
        TextStyle::Plain => {}
        TextStyle::Bold => push("strong"),
        TextStyle::Italic => push("em"),
        TextStyle::BoldItalic => {
            push("em");
            push("strong");
        }
    }

    token
}

fn syntax_decor_token(syntax: SyntaxToken) -> &'static str {
    match syntax {
        SyntaxToken::Plain => "",
        SyntaxToken::Comment | SyntaxToken::Doc => "syntaxComment",
        SyntaxToken::Keyword => "syntaxKeyword",
        SyntaxToken::Function | SyntaxToken::Macro => "syntaxFunction",
        SyntaxToken::Variable | SyntaxToken::Property => "syntaxVariable",
        SyntaxToken::String => "syntaxString",
        SyntaxToken::Escape => "mono",
        SyntaxToken::Number => "syntaxNumber",
        SyntaxToken::Constant => "pending",
        SyntaxToken::Type | SyntaxToken::Tag => "syntaxType",
        SyntaxToken::Heading => "title",
        SyntaxToken::Link => "mdLink",
        SyntaxToken::Operator => "syntaxOperator",
        SyntaxToken::Punctuation => "syntaxPunctuation",
        SyntaxToken::Inserted => "syntaxString",
        SyntaxToken::Deleted => "syntaxKeyword",
        SyntaxToken::Quote => "mdQuote",
        SyntaxToken::List => "mdListBullet",
    }
}

fn image_size(rendered: &RenderedFragment) -> (f64, f64) {
    let width = f64::from(rendered.intrinsic_width_px).ceil().max(1.0);
    let height = f64::from(rendered.intrinsic_height_px).ceil().max(1.0);
    (width, height)
}

fn trim_line_break(mut text: String) -> String {
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }

    text
}
