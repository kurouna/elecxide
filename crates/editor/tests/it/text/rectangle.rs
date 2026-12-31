//! 元: elecxzy `keybinds/EmacsCommands.rectangle.test.ts`。計算そのものは `transform` で確かめる。

use editor::{Input, Shape};
use settings::Settings;
use style::Face;
use testkit::{Harness, SIZES, check};

/// 1 行目の 1 桁から最後の行の 3 桁までを、矩形で選んだところ。
fn selected() -> Harness {
    let mut h = Harness::new("a|bcdef\nx\nghijkl");
    h.keys("C-x Space C-n C-n");
    h.editor.select(Some(1), h.text().len() - 3, &mut h.host);
    h.keys("C-x Space");
    assert!(h.editor.view().is_rectangle(), "{}", h.state());
    h
}

fn top(h: &Harness) -> (&str, Shape) {
    h.editor.kill_ring().current().map_or(("", Shape::Text), |k| (&k.text, k.shape))
}

#[test]
fn the_mode_toggles_and_keeps_the_mark() {
    let mut h = Harness::new("a|bc\ndef");
    assert_eq!(h.keys("C-x Space").message(), "Rectangle Mark mode enabled");
    h.keys("C-n");
    assert_eq!(h.state(), "a¦bc\nd|ef");
    assert_eq!(h.keys("C-x Space").message(), "Rectangle Mark mode disabled");
    assert_eq!(h.state(), "abc\nd|ef");
    // 普通の選択は、そのまま矩形になる
    h.keys("C-Space C-f C-x Space");
    assert!(h.editor.view().is_rectangle());
    assert_eq!(h.keys("C-g").state(), "abc\nde|f");
}

#[test]
fn killing_copying_and_deleting() {
    for keys in ["C-x r k", "C-w"] {
        let mut h = selected();
        assert_eq!(h.keys(keys).message(), "Killed rectangle");
        assert_eq!(h.text(), "adef\nx\ngjkl");
        assert_eq!(top(&h), ("bc\n  \nhi", Shape::Rectangle));
        assert_eq!(h.host.clipboard.as_deref(), Some("bc\n  \nhi"));
        assert_eq!(h.keys("C-/").text(), "abcdef\nx\nghijkl");
    }
    let mut h = selected();
    assert_eq!(h.keys("M-w").message(), "Copied rectangle");
    assert_eq!((h.text().as_str(), h.editor.view().is_mark_active()), ("abcdef\nx\nghijkl", false));
    assert_eq!(top(&h).1, Shape::Rectangle);
    for keys in ["C-d", "Backspace"] {
        let mut h = selected();
        assert_eq!(h.keys(keys).message(), "Deleted rectangle");
        assert_eq!((h.text().as_str(), top(&h).0), ("adef\nx\ngjkl", ""));
    }
}

#[test]
fn a_mark_is_needed_before_asking() {
    for keys in ["C-x r k", "C-x r t", "C-x r s"] {
        let mut h = Harness::new("a|b");
        assert_eq!(h.keys(keys).message(), "The mark is not set now, or the region is empty.");
        assert_eq!(h.editor.prompt(), None);
    }
    assert_eq!(Harness::new("a|b").keys("C-x r y").message(), "Rectangle ring is empty");
}

#[test]
fn yanking_goes_back_in_as_a_rectangle() {
    for keys in ["C-y", "C-x r y"] {
        let mut h = selected();
        h.keys("C-w");
        h.open("other.txt", "1|2\n34\n56\n");
        assert_eq!(h.keys(keys).state(), "1bc2\n3  4\n5hi|6\n");
        assert_eq!(h.keys("C-/").text(), "12\n34\n56\n");
    }
    let mut h = selected();
    h.keys("C-w");
    h.open("other.txt", "|1\n2\n3");
    assert_eq!(h.keys("C-u 2 C-y").text(), "bcbc1\n    2\nhihi3");
    // 1 行しかない入力欄では、続いた文字として入る
    h.keys("M-x C-y");
    assert_eq!(h.editor.prompt().map(|p| p.1), Some("bc    hi".into()));
}

#[test]
fn yank_pop_swaps_between_shapes() {
    let mut h = Harness::new("|word\nab\ncd");
    h.keys("M-d");
    h.editor.select(Some(1), 5, &mut h.host);
    h.keys("C-x Space C-w");
    assert_eq!(top(&h), ("a\nc", Shape::Rectangle));
    h.open("t", "1|2\n34");
    assert_eq!(h.keys("C-y").state(), "1a2\n3c|4");
    assert_eq!(h.keys("M-y").state(), "1word|2\n34");
    assert_eq!(h.keys("M-y").state(), "1a2\n3c|4");
    assert_eq!(h.keys("C-/").text(), "12\n34", "入れ替えも 1 回で戻る");
}

#[test]
fn a_kill_after_a_rectangle_is_a_new_one() {
    let mut h = selected();
    h.keys("C-w C-k");
    assert_eq!(top(&h), ("jkl", Shape::Text));
}

#[test]
fn replacing_and_duplicating() {
    let mut h = selected();
    h.keys("C-x r t # # Enter");
    assert_eq!(h.text(), "a##def\nx##\ng##jkl");
    let mut h = selected();
    assert_eq!(h.keys("C-c l").message(), "Duplicated rectangle");
    assert_eq!(h.text(), "abcbcdef\nx\nghihijkl");
}

#[test]
fn registers_keep_the_shape() {
    let mut h = selected();
    h.keys("C-x r s a M-> Enter C-x r i a");
    assert_eq!(h.text(), "abcdef\nx\nghijkl\nbc\n  \nhi");
}

#[test]
fn typing_does_not_replace_the_text_in_between() {
    let mut h = selected();
    h.keys("Z");
    assert_eq!(h.text(), "abcdef\nx\nghiZjkl");
    assert!(!h.editor.view().is_mark_active());
}

#[test]
fn only_the_rectangle_is_highlighted() {
    let h = selected();
    let regions: Vec<String> = h.frame().windows[0]
        .rows
        .iter()
        .map(|r| r.spans.iter().filter(|s| s.1 == Face::Region).map(|s| format!("{:?}", s.0)).collect())
        .collect();
    assert_eq!(regions, ["1..3", "", "1..3"]);
}

#[test]
fn lines_do_not_wrap_while_selecting_a_rectangle() {
    let mut h = Harness::with_settings(Settings { line_wrapping: true, ..Settings::default() });
    let _ = h.send(Input::Resize { width: 40., height: 20., line_height: 1., sizes: SIZES });
    h.open("t", &format!("|{}\nb", "x".repeat(100)));
    let rows = |h: &Harness| h.frame().windows[0].rows.len();
    assert_eq!(rows(&h), 4);
    assert_eq!(rows(h.keys("C-x Space")), 2);
    assert_eq!(rows(h.keys("C-x Space")), 4);
}

#[test]
fn region_commands_use_the_lines_of_a_rectangle() {
    check("|b\na\nc", "C-x Space C-n C-e M-x s o r t - l i n e s Enter", "a\nb|\nc");
}

/// 写すだけなら本文は変わらず、消すだけならキルリングは変わらない。
#[test]
fn copying_and_deleting_touch_only_one_side() {
    let mut h = selected();
    let before = h.text();
    h.command("copy-rectangle-as-kill");
    assert_eq!((h.text(), top(&h).1), (before.clone(), Shape::Rectangle));
    let copied = top(&h).0.to_owned();

    let mut h = selected();
    h.command("delete-rectangle");
    assert_ne!(h.text(), before);
    assert_eq!(h.editor.kill_ring().iter().count(), 0, "写していない");
    let deleted = h.text();
    let mut h = selected();
    h.command("kill-rectangle");
    assert_eq!((h.text(), top(&h).0), (deleted, copied.as_str()));
}
