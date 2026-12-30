//! 元: elecxzy `keybinds/KeyResolver.test.ts` (KeyboardEvent → 表記)

use editor::Chord;
use gpui::{Keystroke, Modifiers};
use ui_gpui::input::keys::chord;

fn show(key: &str, key_char: Option<&str>, modifiers: Modifiers) -> Option<String> {
    let stroke = Keystroke { modifiers, key: key.into(), key_char: key_char.map(Into::into) };
    chord(&stroke).as_ref().map(Chord::to_string)
}

#[test]
fn keys_become_chords() {
    let none = Modifiers::default();
    let shift = Modifiers { shift: true, ..none };
    let ctrl = Modifiers { control: true, ..none };
    let alt = Modifiers { alt: true, ..none };
    let cases = [
        ("a", Some("a"), none, "a"),
        ("a", Some("A"), shift, "A"),
        ("a", Some("A"), none, "A"), // Caps Lock
        ("1", Some("!"), shift, "!"),
        ("x", None, ctrl, "C-x"),
        ("z", Some("Z"), Modifiers { shift: true, ..alt }, "M-Z"),
        ("<", Some("<"), alt, "M-<"),
        ("space", Some(" "), ctrl, "C-Space"),
        ("space", Some(" "), shift, "Space"),
        ("left", None, shift, "S-ArrowLeft"),
        ("tab", None, Modifiers { shift: true, ..ctrl }, "C-S-Tab"),
        ("f12", None, none, "F12"),
        ("\\", None, ctrl, "C-\\"),
    ];
    for (key, key_char, modifiers, expected) in cases {
        assert_eq!(show(key, key_char, modifiers).as_deref(), Some(expected), "{key}");
    }
    assert_eq!(show("back", None, none), None);
}
