//! 元: elecxzy `keybinds/KeyResolver.test.ts`、`utils/{prefixArgInput,universalArgument}.test.ts`

use editor::{Chord, Handled, Input, Key, Preedit};
use proptest::prelude::*;
use testkit::Harness;

#[test]
fn notation() {
    for s in ["C-x", "M-<", "C-M-%", "C-S-Tab", "F12", "Space", "C--", "-", "C-ArrowLeft", "\\"] {
        assert_eq!(Chord::parse(s).map(|c| c.to_string()).as_deref(), Some(s), "{s}");
    }
    assert_eq!(Chord::parse("\\C-s"), Chord::parse("C-s"));
    assert_eq!(Chord::parse("M-S-z"), Chord::parse("M-Z"));
    assert_eq!(Chord::parse("RET"), Chord::parse("Enter"));
    for bad in ["", "S-1", "C-", "X-a", "F0", "F99", "Foo"] {
        assert_eq!(Chord::parse(bad), None, "{bad}");
    }
}

#[test]
fn an_unbound_letter_is_left_to_the_text_input() {
    let mut h = Harness::new("|");
    let a = Input::Key(Chord::plain(Key::Char('a')));
    assert_eq!(h.send(a.clone()), Handled::No);
    assert_eq!(h.text(), "");
    h.keys("C-x");
    assert!(!h.editor.accepts_text());
    assert_eq!(h.send(a), Handled::Yes);
    assert_eq!(h.message(), "C-x a is undefined");
}

#[test]
fn text_in_the_middle_of_a_sequence_is_a_key() {
    // OS によっては、キーでなく文字だけが届く
    let mut h = Harness::new("|a");
    h.keys("C-x");
    let _ = h.send(Input::Text("3".into()));
    assert_eq!(h.frame().windows.len(), 2);
}

/// 変換を通すと困る所では、IME を外させる。
#[test]
fn text_input_is_refused_where_single_keys_are_expected() {
    let accepts = |keys: &str| Harness::new("|a").keys(keys).editor.accepts_text();
    assert!(accepts("C-f") && accepts("C-x b") && accepts("C-s"));
    assert!(accepts("M-z"), "「。」まで消す、のように日本語も打つ");
    for keys in ["C-x", "C-u", "C-q", "C-x r i", "M-x", "x C-x k Enter"] {
        assert!(!accepts(keys), "{keys}");
    }
}

#[test]
fn a_sequence_can_be_cancelled() {
    let mut h = Harness::new("|");
    assert_eq!(h.keys("C-x").message(), "C-x-");
    assert_eq!(h.keys("C-g").message(), "Quit");
    assert_eq!(h.keys("b").text(), "b");
}

#[test]
fn an_argument_is_shown_and_used_once() {
    let mut h = Harness::new("|");
    assert_eq!(h.keys("C-u").message(), "C-u 4");
    assert_eq!(h.keys("C-u").message(), "C-u 16");
    assert_eq!(h.keys("1 2").message(), "C-u 12");
    h.keys("a a");
    assert_eq!(h.text(), "a".repeat(13));
}

#[test]
fn a_huge_argument_does_not_hang() {
    let mut h = Harness::new("|");
    h.keys("C-u 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 a");
    assert_eq!(h.text().len(), constants::editing::MAX_REPEAT as usize);
}

#[test]
fn composing_does_not_change_the_text() {
    let mut h = Harness::new("a|b");
    let _ = h.send(Input::Preedit(Preedit { text: "にほん".into(), ..Preedit::default() }));
    assert_eq!(h.text(), "ab");
    assert_eq!(h.frame().windows[0].rows[0].text, "aにほんb");
    let _ = h.send(Input::Text("日本".into()));
    assert_eq!(h.state(), "a日本|b");
    assert_eq!(h.frame().windows[0].rows[0].text, "a日本b");
}

proptest! {
    #[test]
    fn printing_and_parsing_agree(c in any::<char>(), ctrl: bool, alt: bool, command: bool) {
        prop_assume!(!c.is_whitespace() && !c.is_control());
        let chord = Chord { ctrl, alt, command, ..Chord::plain(Key::Char(c)) };
        // 先頭の `\` は `\C-s` のためのもので、修飾と一緒には書けない
        prop_assume!(c != '\\' || !(ctrl || alt || command));
        prop_assert_eq!(Chord::parse(&chord.to_string()), Some(chord));
    }

    #[test]
    fn any_string_is_parsed_without_panicking(s: String) {
        let _ = Chord::parse_sequence(&s);
    }
}
