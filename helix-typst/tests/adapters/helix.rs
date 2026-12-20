use helix_view::input::KeyCode;
use quickcheck::{quickcheck, TestResult};

use super::HelixSession;

quickcheck! {
    fn named_keys_and_characters_map_to_helix_keys(index: u8, function: u8, character: u8) -> TestResult {
        const NAMES: &[&str] = &[
            "escape", "enter", "backspace", "delete", "insert", "tab", "left", "right",
            "up", "down", "home", "end", "page_up", "page_down",
        ];
        let name = NAMES[index as usize % NAMES.len()];
        let named = HelixSession::key_code(&tern_sdk::Key::named(name));
        let function = HelixSession::key_code(&tern_sdk::Key::named(format!(
            "f{}",
            1 + function % 12
        )));
        let character = char::from(b'a' + character % 26);
        let character = HelixSession::key_code(&tern_sdk::Key {
            name: character.to_string(),
            text: Some(character.to_string()),
            ..Default::default()
        });

        TestResult::from_bool(
            named.is_some()
                && matches!(function, Some(KeyCode::F(_)))
                && matches!(character, Some(KeyCode::Char(_))),
        )
    }
}
