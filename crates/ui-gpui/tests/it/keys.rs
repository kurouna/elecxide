//! 元: elecxzy `keybinds/KeyResolver.test.ts` (KeyboardEvent → 表記)

use constants::keys::{KeyNames, LINUX, MACOS, WINDOWS};
use editor::Chord;
use gpui::{Keystroke, Modifiers};
use ui_gpui::input::keys::{chord, text_of};

const US: &str = "English (US)";

fn show(key: &str, key_char: Option<&str>, modifiers: Modifiers) -> Option<String> {
    show_on(&platform::KEYS, US, key, key_char, modifiers)
}

fn show_on(
    names: &KeyNames,
    layout: &str,
    key: &str,
    key_char: Option<&str>,
    modifiers: Modifiers,
) -> Option<String> {
    let stroke = Keystroke { modifiers, key: key.into(), key_char: key_char.map(Into::into) };
    chord(&stroke, names, layout).as_ref().map(Chord::to_string)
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
        // Caps Lock。キーの大小は、Shift だけで決める
        ("a", Some("A"), none, "a"),
        ("a", Some("a"), shift, "A"),
        ("eacute", Some("É"), none, "é"),
        ("ß", Some("ß"), shift, "ß"),
        ("1", Some("!"), shift, "!"),
        ("x", None, ctrl, "C-x"),
        ("z", Some("Z"), Modifiers { shift: true, ..alt }, "M-Z"),
        ("<", Some("<"), alt, "M-<"),
        ("space", Some(" "), ctrl, "C-Space"),
        ("space", Some(" "), shift, "S-Space"),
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

/// 「半角/全角」と「変換」は、OS ごとに違う名前で来る。
#[test]
fn japanese_keys_have_other_names_on_each_system() {
    const JIS: &str = "Japanese";
    let none = Modifiers::default();
    let shift = Modifiers { shift: true, ..none };
    let ctrl = Modifiers { control: true, ..none };
    let width = Some("ZenkakuHankaku");
    let cases = [
        (&WINDOWS, "", "f23", None, none, width),
        (&WINDOWS, "", "f24", None, none, Some("Convert")),
        (&LINUX, JIS, "zenkaku_hankaku", None, none, width),
        (&LINUX, JIS, "henkan_mode", None, none, Some("Convert")),
        (&LINUX, JIS, "f23", None, none, Some("F23")),
        // gpui は、知らないキーに、同じ場所にある US 配列の文字を付ける
        (&LINUX, JIS, "`", None, none, width),
        (&LINUX, JIS, "~", None, none, width),
        // 本物の文字には、打った文字が付いている。Ctrl と一緒だと付かない
        (&LINUX, JIS, "`", Some("`"), none, Some("`")),
        (&LINUX, JIS, "`", None, ctrl, Some("C-`")),
        // ほかの配列のその場所は、後の文字と合わさるキーかもしれない
        (&LINUX, "English (US, intl., with dead keys)", "`", None, none, None),
        (&MACOS, JIS, "`", Some("`"), none, Some("`")),
        // 名前が文字でなくても、打った文字が付いていれば文字。ほかの道で届くと、変換中の文字を追い越す
        (&LINUX, JIS, "decimal", Some("."), none, Some(".")),
        (&LINUX, US, "eacute", Some("é"), none, Some("é")),
        (&LINUX, US, "eacute", Some("É"), shift, Some("É")),
        (&LINUX, JIS, "decimal", None, ctrl, None),
        (&LINUX, JIS, "menu", None, none, None),
    ];
    for (names, layout, key, key_char, modifiers, expected) in cases {
        assert_eq!(show_on(names, layout, key, key_char, modifiers).as_deref(), expected, "{layout} {key}");
    }
    // 打った文字の無いキーを、文字にしない
    for names in [&WINDOWS, &LINUX, &MACOS] {
        for typed in [None, Some("")] {
            assert_eq!(show_on(names, US, "e", typed, none), None);
            assert_eq!(show_on(names, US, "e", typed, shift), None);
        }
    }
}

/// 本文には、Caps Lock も効いた文字が入る。キーとして読む所には、キーの文字が届く。
#[test]
fn caps_lock_changes_the_text_but_not_the_key() {
    let (none, shift) = (Modifiers::default(), Modifiers { shift: true, ..Modifiers::default() });
    for (key, key_char, modifiers, key_as, text) in [
        ("p", "P", none, 'p', 'P'),
        ("p", "p", shift, 'P', 'p'),
        ("p", "p", none, 'p', 'p'),
        ("1", "!", shift, '!', '!'),
        ("eacute", "É", none, 'é', 'É'),
    ] {
        let stroke = Keystroke { modifiers, key: key.into(), key_char: Some(key_char.into()) };
        let chord = chord(&stroke, &platform::KEYS, US).expect("a key");
        assert_eq!(chord.printable(), Some(key_as), "{key}");
        assert_eq!([false, true].map(|is_text| text_of(&stroke, chord, is_text)), [key_as, text].map(Some));
    }
    let stroke = Keystroke { modifiers: none, key: "left".into(), key_char: None };
    assert_eq!(text_of(&stroke, chord(&stroke, &platform::KEYS, US).expect("a key"), true), None);
}
