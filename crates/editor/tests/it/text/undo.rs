//! 元: elecxzy `core/Buffer.undo.test.ts`、`core/Buffer.test.ts`、`core/Buffer.edge.test.ts`

use proptest::prelude::*;
use testkit::Harness;

/// 打った後、本文が変わらなくなるまで undo し、途中の本文を並べる。
fn undo_steps(h: &mut Harness) -> Vec<String> {
    let mut steps = vec![h.text()];
    while h.keys("C-/").message() == "Undo!" {
        steps.push(h.text());
    }
    steps
}

#[test]
fn typing_groups_break_at_words_phrases_and_brackets() {
    let steps = |s: &str| {
        let mut h = Harness::new("|");
        h.type_text(s);
        undo_steps(&mut h)
    };
    assert_eq!(steps("abc"), ["abc", ""]);
    assert_eq!(steps("ab cd"), ["ab cd", "ab ", "ab", ""]);
    assert_eq!(steps("はい、次"), ["はい、次", "はい、", ""]);
    assert_eq!(steps("a..b"), ["a..b", "a..", ""]);
    assert_eq!(steps("a(b)"), ["a(b)", "a(b", "a(", "a", ""]);
    assert_eq!(steps("「あ"), ["「あ", "「", ""]);
}

/// ほかを見て戻ったら、続きの入力とはみなさない。見ずに打っている間は、尋ねられても続き。
#[test]
fn looking_elsewhere_starts_a_new_group() {
    for away in ["C-x 2 C-x o C-x o", "C-x 2 C-x o", "C-x b * s c r a t c h * Enter C-x b t . t x t Enter"] {
        let mut h = Harness::default();
        h.open("t.txt", "|");
        h.type_text("ab").keys(away);
        assert_eq!(h.editor.buffer().name, "t.txt", "{away}");
        h.keys("M-> Q");
        assert_eq!(h.text(), "abQ", "{away}");
        assert_eq!(h.keys("C-/").text(), "ab", "{away}");
    }
    let mut h = Harness::new("|");
    h.type_text("ab").keys("M-x C-g").type_text("c");
    assert_eq!(h.keys("C-/").text(), "");
}

#[test]
fn a_long_run_is_split() {
    let mut h = Harness::new("|");
    h.type_text(&"x".repeat(70));
    assert!(undo_steps(&mut h).len() >= 3);
}

#[test]
fn moving_away_starts_a_new_group() {
    let mut h = Harness::new("|");
    h.type_text("ab").keys("C-b C-f").type_text("c");
    // 同じ位置へ戻れば続きとして扱う
    assert_eq!(undo_steps(&mut h), ["abc", ""]);
    let mut h = Harness::new("|");
    h.type_text("ab").keys("C-a").type_text("c");
    assert_eq!(undo_steps(&mut h), ["cab", "ab", ""]);
}

#[test]
fn deletions_in_one_direction_are_one_group() {
    let mut h = Harness::new("abcdef|");
    h.keys("Backspace Backspace Backspace");
    assert_eq!(undo_steps(&mut h), ["abc", "abcdef"]);
    let mut h = Harness::new("|abcdef");
    h.keys("C-d C-d");
    assert_eq!(undo_steps(&mut h), ["cdef", "abcdef"]);
}

#[test]
fn a_paste_stands_alone() {
    let mut h = Harness::new("|");
    h.host.clipboard = Some("xyz".into());
    h.type_text("a").keys("C-y").type_text("b");
    assert_eq!(undo_steps(&mut h), ["axyzb", "axyz", "a", ""]);
}

#[test]
fn undo_and_redo_restore_the_cursor() {
    let mut h = Harness::new("one| two");
    h.type_text("X").keys("C-e C-/");
    assert_eq!(h.state(), "one| two");
    h.keys("C-a M-_");
    assert_eq!((h.state().as_str(), h.message()), ("oneX| two", "Redo!"));
    h.keys("M-_");
    assert_eq!(h.message(), "No further redo information");
}

#[test]
fn a_new_edit_forgets_the_redo() {
    let mut h = Harness::new("|");
    h.type_text("a").keys("C-/").type_text("b").keys("M-_");
    assert_eq!((h.text().as_str(), h.message()), ("b", "No further redo information"));
}

#[test]
fn undoing_back_to_the_saved_text_is_unmodified() {
    let mut h = Harness::new("a|");
    h.type_text("b").keys("C-x C-s");
    assert!(!h.editor.buffer().is_modified());
    h.type_text("c");
    assert!(h.editor.buffer().is_modified());
    h.keys("C-/");
    assert!(!h.editor.buffer().is_modified());
    h.keys("C-/");
    assert!(h.editor.buffer().is_modified());
    h.keys("M-_");
    assert!(!h.editor.buffer().is_modified());
}

#[test]
fn the_history_is_limited_but_stays_modified() {
    let mut h = Harness::with_settings(settings::Settings { max_undo: 3, ..Default::default() });
    h.open("t.txt", "|");
    for _ in 0..5 {
        h.type_text("a ");
    }
    assert_eq!(undo_steps(&mut h).len(), 4);
    assert!(h.editor.buffer().is_modified(), "捨てた編集があるので、保存した内容には戻れない");
}

#[test]
fn a_repeated_edit_is_one_undo() {
    let mut h = Harness::new("a b c d|");
    h.keys("C-u 3 M-Backspace");
    assert_eq!(h.text(), "a ");
    h.keys("C-/");
    assert_eq!(h.text(), "a b c d");
}

proptest! {
    /// どんな操作の列でも、全部 undo すれば元に戻り、全部 redo すれば最後に戻る。
    #[test]
    fn undo_and_redo_are_inverse(ops in prop::collection::vec(0..14usize, 1..60)) {
        const KEYS: &[&str] = &[
            "a", "あ", "Space", "Enter", "Backspace", "C-d", "C-k", "C-y", "C-a", "C-e", "C-b", "M-d", "C-t", "M-u",
        ];
        let mut h = Harness::new("one two\n三つ|目 four\n");
        let start = h.text();
        for op in ops {
            h.keys(KEYS[op]);
        }
        let end = h.text();
        while h.keys("C-/").message() == "Undo!" {}
        prop_assert_eq!(h.text(), start);
        while h.keys("M-_").message() == "Redo!" {}
        prop_assert_eq!(h.text(), end);
    }
}
