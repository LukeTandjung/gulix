use helix_core::Position;
use helix_view::graphics::{Color, CursorKind, Modifier};
use quickcheck::{quickcheck, TestResult};
use tui::buffer::Buffer;

use super::{apply_cursor, AnsiWriter};

quickcheck! {
    fn ansi_output_preserves_generated_text_and_styles(
        character: u8,
        red: u8,
        green: u8,
        blue: u8,
        bold: bool
    ) -> TestResult {
        let character = char::from(b'a' + character % 26);
        let mut buffer = Buffer::empty(helix_view::graphics::Rect::new(0, 0, 1, 1));
        let mut style = helix_view::graphics::Style::default()
            .fg(Color::Rgb(red, green, blue))
            .bg(Color::Rgb(blue, green, red));
        if bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        buffer.set_string(0, 0, &character.to_string(), style);
        let rows = AnsiWriter::rows(&buffer).unwrap();
        let style_preserved = rows[0].contains("38;2;") && rows[0].contains("48;2;");
        let bold_preserved = rows[0].contains("\u{1b}[1m") == bold;

        TestResult::from_bool(
            rows[0].contains(character) && style_preserved && bold_preserved,
        )
    }

    fn cursor_kinds_apply_their_expected_modifiers(kind: u8) -> TestResult {
        let kind = match kind % 4 {
            0 => CursorKind::Block,
            1 => CursorKind::Bar,
            2 => CursorKind::Underline,
            _ => CursorKind::Hidden,
        };
        let mut buffer = Buffer::with_lines(vec!["x"]);
        apply_cursor(&mut buffer, Position::new(0, 0), kind);
        let cell = buffer.get(0, 0).unwrap();
        let valid = match kind {
            CursorKind::Block | CursorKind::Bar => cell.modifier.contains(Modifier::REVERSED),
            CursorKind::Underline => {
                cell.modifier.contains(Modifier::BOLD)
                    && cell.underline_style == helix_view::graphics::UnderlineStyle::Line
            }
            CursorKind::Hidden => cell.modifier.is_empty(),
        };

        TestResult::from_bool(valid)
    }
}
