//! Preview editor session use case: input policy, active fragment, and frame scheduling.

use std::{path::PathBuf, time::Duration};

use tern_sdk::{wire::Event as WireEvent, Event, Input};

use crate::{
    core::{Msg, RenderContext, Theme},
    ports::{EditorHost, PreviewSurface, SnapshotMain, SurfaceCapabilities},
};

use super::{
    active::ActiveFragment,
    document::DocumentPreview,
    runtime::RenderRuntime,
    view::{caret_shape, frame_model, BuiltFrame},
};

/// Runs the preview editor loop over the surface and editor host capabilities.
pub fn run_session<S, E>(
    mut surface: S,
    editor: &mut E,
    runtime: &mut RenderRuntime,
) -> anyhow::Result<()>
where
    S: PreviewSurface,
    E: EditorHost,
{
    let caps = surface.capabilities();
    editor.resize(caps.cols);
    let source_root = editor.source_root();
    let mut theme = editor.theme(caps.dark);
    let mut caret = caret_shape(editor.mode());
    surface.style(&theme)?;
    let mut context = render_context(&theme, &caps, source_root.clone());
    let mut document = DocumentPreview::new(editor.current_rope(), context.clone())
        .map_err(|error| anyhow::anyhow!("invalid initial fragments: {error:?}"))?;
    let mut active = ActiveFragment::new();
    let mut segments = Vec::new();
    let mut cursor_node: Option<String> = None;
    let mut synchronize_initial = true;
    let mut revealed_initial = false;
    let mut initial_reveal_pending = false;
    let mut dirty = true;
    let mut reveal_cursor = false;

    loop {
        let caps = surface.capabilities();
        let next_theme = editor.theme(caps.dark);
        if next_theme != theme {
            theme = next_theme;
            surface.style(&theme)?;
            dirty = true;
        }
        let next_caret = caret_shape(editor.mode());
        if next_caret != caret {
            caret = next_caret;
            dirty = true;
        }
        let next_context = render_context(&theme, &caps, source_root.clone());
        if next_context != context {
            context = next_context;
            dirty = true;
        }

        runtime.schedule_missing(&mut document, context.clone());
        if runtime.poll(&mut document) {
            dirty = true;
        }
        let cursor = editor.current_cursor();
        if active.synchronize(&mut document, cursor, !synchronize_initial) {
            dirty = true;
        }
        synchronize_initial = false;

        if dirty {
            let snapshot = editor.snapshot()?;
            let mut previews = Vec::new();
            if matches!(snapshot.main, SnapshotMain::Content(_)) {
                previews = active.previews(&mut document);
            }

            for preview in &mut previews {
                preview.blob = surface.blob(
                    preview.rendered.svg.clone().into_bytes(),
                    Some("image/svg+xml"),
                )?;
            }

            let frame = frame_model(snapshot, editor.mode(), caret, caps, previews);
            let BuiltFrame {
                view,
                segments: next_segments,
                cursor_node: next_cursor,
            } = frame;
            surface.render(view, next_cursor.as_deref())?;
            let cursor_changed = next_cursor != cursor_node;
            segments = next_segments;
            cursor_node = next_cursor;
            dirty = false;

            if reveal_cursor || cursor_changed {
                if let Some(id) = &cursor_node {
                    surface.reveal(id)?;
                }
                reveal_cursor = false;
            }
        }

        if editor.handle_callbacks() {
            dirty = true;
        }

        let Some(event) = surface.next(Some(Duration::from_millis(50)))? else {
            if initial_reveal_pending {
                surface.scroll_start()?;
                revealed_initial = true;
                initial_reveal_pending = false;
            }
            continue;
        };
        match event {
            Input::Key(key) if key.is("ctrl+c") => break,
            Input::Key(key) => {
                active.resume();
                let previous_source = editor.current_rope();
                editor.dispatch_key(&key);
                if editor.should_close() {
                    break;
                }
                let source = editor.current_rope();
                if source != previous_source {
                    apply_edited_source(&mut active, &mut document, source)?;
                }
                dirty = true;
                reveal_cursor = true;
            }
            Input::Msg(Msg::Reveal(id), _) => {
                if let Some(position) = active.reveal(id, &mut document) {
                    editor.select(position);
                }
                dirty = true;
                reveal_cursor = true;
            }
            Input::Msg(Msg::Deactivate, _) => {
                active.resume();
                active.deactivate(&mut document);
                dirty = true;
            }
            Input::Msg(Msg::Focus { segment }, _) => {
                active.resume();
                if let Some(info) = segments.iter().find(|info| info.index == segment) {
                    surface.focus(Some(&info.node_id))?;
                }
            }
            Input::Msg(Msg::Edit { segment, edit }, _) => {
                active.resume();
                let previous_source = editor.current_rope();
                if let Some(info) = segments.iter().find(|info| info.index == segment) {
                    editor.apply_utf16_edit(info.start_char, info.utf16_len, &edit);
                }
                let source = editor.current_rope();
                if source != previous_source {
                    apply_edited_source(&mut active, &mut document, source)?;
                }
                dirty = true;
                reveal_cursor = true;
            }
            Input::Event(event) => {
                if !revealed_initial && matches!(event, Event::Resize(_)) {
                    initial_reveal_pending = true;
                }
                if matches!(event, WireEvent::Focus(_)) {
                    active.resume();
                    continue;
                }
                let focus_lost = match &event {
                    Event::Visible(event) => !event.visible,
                    Event::Resize(event) => event.visible == Some(false),
                    _ => matches!(event.name(), "blur" | "focusout" | "deactivate"),
                };
                if focus_lost {
                    active.suspend(&mut document);
                }
                let focus_gained = match &event {
                    Event::Visible(event) => event.visible,
                    _ => matches!(event.name(), "focus" | "focusin" | "activate"),
                };
                if focus_gained {
                    active.resume();
                }
                editor.resize(surface.capabilities().cols);
                dirty = true;
            }
        }
    }

    surface.close()?;
    Ok(())
}

fn render_context(
    theme: &Theme,
    caps: &SurfaceCapabilities,
    source_root: PathBuf,
) -> RenderContext {
    const MONOSPACE_ADVANCE_EM: f32 = 0.6;
    let cell_width = if caps.cell_width > 0.0 {
        caps.cell_width as f32
    } else {
        8.0
    };
    let body_font_size_px = if caps.cell_width > 0.0 {
        cell_width / MONOSPACE_ADVANCE_EM
    } else if caps.cell_height > 0.0 {
        caps.cell_height as f32 * 0.8
    } else {
        16.0
    };

    RenderContext {
        body_font_size_px,
        foreground_rgba: theme.text,
        background_rgba: theme.background,
        dark: theme.dark,
        available_width_px: caps.cols.saturating_sub(8).max(1) as f32 * cell_width,
        source_root,
    }
}

fn apply_edited_source(
    active: &mut ActiveFragment,
    document: &mut DocumentPreview,
    source: helix_core::Rope,
) -> anyhow::Result<()> {
    document
        .replace_source(source)
        .map_err(|error| anyhow::anyhow!("invalid edited fragments: {error:?}"))?;
    active.reconcile_after_edit(document);

    Ok(())
}
