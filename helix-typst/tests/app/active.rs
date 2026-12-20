use quickcheck::{quickcheck, TestResult};

use crate::{adapters::HelixSession, ports::EditorHost, DocumentPreview, RenderContext};

use super::ActiveFragment;

fn preview_document(session: &HelixSession) -> DocumentPreview {
    let context = RenderContext {
        body_font_size_px: 16.0,
        foreground_rgba: [0.0, 0.0, 0.0, 1.0],
        background_rgba: [1.0, 1.0, 1.0, 1.0],
        dark: false,
        available_width_px: 640.0,
        source_root: std::path::PathBuf::from("."),
    };
    DocumentPreview::new(session.current_rope(), context).unwrap()
}

fn insert_mode_key() -> tern_sdk::Key {
    tern_sdk::Key {
        name: "i".into(),
        text: Some("i".into()),
        ..Default::default()
    }
}

quickcheck! {
    fn cursor_position_determines_active_fragment(cursor: usize) -> TestResult {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("sample.typ");
        let source = "= Title\n\nA paragraph.\n\n```rust\nfn main() {}\n```\n";
        std::fs::write(&path, source).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _runtime_context = runtime.enter();
        let mut helix = HelixSession::new(Some(&path)).unwrap();
        helix.dispatch_key(&insert_mode_key());
        helix.dispatch_key(&tern_sdk::Key::named("escape"));
        let mut document = preview_document(&helix);

        let (id, _) = {
            let mut presentations = document
                .presentations(None)
                .expect("block presentation");
            presentations.next().expect("code block")
        };
        let mut active = ActiveFragment::new();
        let position = cursor % (source.chars().count() + 1);
        helix.select(position);
        active.synchronize(&mut document, helix.current_cursor(), false);
        let start = source.find("```rust").unwrap();
        let end = start + "```rust\nfn main() {}\n```".chars().count();
        let expected = position > start && position < end;

        TestResult::from_bool(
            active.active() == expected.then_some(id)
                && {
                    active.suspend(&mut document);
                    active.active().is_none()
                },
        )
    }
}
