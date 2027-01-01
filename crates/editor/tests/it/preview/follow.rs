//! 元の本文に付いて行くこと。

use editor::{Effect, Input, Task};

use super::{drawn, open, preview, resize, window};
use testkit::Harness;

/// 左に元、右にプレビューを並べ、元を選んでいる状態にする。
fn beside(source: &str) -> Harness {
    let mut h = Harness::default();
    resize(&mut h, 120, 20);
    h.open("a.md", source);
    h.keys("C-x 3 C-x o C-c v C-x o");
    h
}

fn other(h: &Harness) -> editor::WindowFrame {
    let focus = h.window();
    h.frame().windows.into_iter().find(|w| w.id != focus).expect("two panes")
}

fn texts(w: &editor::WindowFrame) -> Vec<&str> {
    w.rows.iter().map(|r| r.text.as_str()).collect()
}

#[test]
fn typing_is_shown_at_once() {
    let mut h = beside("# a\n\none|\n");
    h.type_text(" two");
    assert_eq!(texts(&other(&h)), ["a", "", "one two"]);
    assert_eq!(h.editor.buffer().name, "a.md", "選んでいるペインは変わらない");
}

/// 続けて打つ間は溜めずに、終わったら最後の本文で 1 度だけ読み直す。
#[test]
fn only_the_last_text_is_read_while_busy() {
    let mut h = beside("a|\n");
    h.hold = true;
    h.type_text("bcd");
    let asked =
        |h: &Harness| h.held.iter().filter(|e| matches!(e, Effect::Start(_, Task::Typeset { .. }))).count();
    assert_eq!(asked(&h), 1);
    h.reply_once();
    assert_eq!((asked(&h), texts(&other(&h))), (1, vec!["ab"]));
    h.reply();
    assert_eq!((asked(&h), texts(&other(&h))), (0, vec!["abcd"]));
}

#[test]
fn a_hidden_preview_waits_until_it_is_shown() {
    let mut h = preview(40, 20, "a\n");
    h.keys("q C-e").type_text("b");
    assert_eq!(h.text(), "ab\n");
    h.hold = true;
    h.type_text("c");
    assert!(h.held.is_empty(), "見えていないものは読まない");
    h.hold = false;
    h.keys("C-c v");
    assert_eq!(drawn(&h), ["abc"]);
}

#[test]
fn the_same_preview_is_used_again() {
    let mut h = preview(40, 20, "a\n");
    let id = h.editor.view().buffer;
    h.keys("C-c v");
    assert_eq!(h.editor.buffer().name, "a.md", "プレビューからは元に戻る");
    h.keys("C-c v");
    assert_eq!(h.editor.view().buffer, id);
    h.keys("q");
    assert_eq!(h.editor.buffer().name, "a.md");
}

fn long() -> String {
    (0..60).map(|n| format!("## h{n}\n\ntext {n}\n\n")).collect()
}

fn scroll(h: &mut Harness, rows: f64) {
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows });
}

#[test]
fn the_preview_scrolls_with_its_source() {
    let mut h = beside(&long());
    scroll(&mut h, 40.);
    assert_eq!(other(&h).rows[0].text, "h10", "元の 40 行目");
    let before = window(&h).rows[0].line;
    // プレビューだけを送っても、元は動かず、元を送るまでそのまま
    let id = other(&h).id;
    let _ = h.send(Input::Scroll { window: id, rows: 8. });
    assert_eq!((window(&h).rows[0].line, other(&h).rows[0].text.as_str()), (before, "h12"));
    scroll(&mut h, 4.);
    assert_eq!(other(&h).rows[0].text, "h11");
}

/// 元が終わりまで来たら、プレビューも終わりまで見える。途中で戻ることも無い。
#[test]
fn the_end_of_the_source_shows_the_end_of_the_preview() {
    let code = "x\n".repeat(80);
    let mut h = Harness::default();
    resize(&mut h, 120, 20);
    open(&mut h, "a.md", &format!("{}```\n{code}```\n\n| a |\n|-|\n| last |\n", long()));
    h.keys("C-x 3 C-x o C-c v C-x o");
    let mut last = 0.;
    for _ in 0..340 {
        scroll(&mut h, 1.);
        let now = other(&h).scroll.expect("long").1;
        assert!(now >= last - 1e-6, "{last} {now}");
        last = now;
    }
    assert!(texts(&other(&h)).contains(&"last"));
}

#[test]
fn it_opens_where_the_source_was_read() {
    let mut h = Harness::default();
    resize(&mut h, 60, 20);
    h.open("a.md", &long());
    h.keys("C-v C-v C-v");
    let line = window(&h).rows[0].line;
    assert!(line > 30);
    h.keys("C-c v");
    assert_eq!(window(&h).rows[0].line, line, "この文書では、どの行も元と同じ番号になる");
}

#[test]
fn a_preview_outlives_its_source() {
    let mut h = beside("a|\n");
    h.keys("C-x k Enter");
    let names = |h: &Harness| h.frame().windows.iter().map(|w| w.mode_line.name.clone()).collect::<Vec<_>>();
    assert!(names(&h).contains(&"*Markdown Preview: a.md*".into()), "{:?}", names(&h));
    h.keys("C-x o");
    h.command("preview-quit");
    assert_eq!(h.message(), "The source is closed");
}

#[test]
fn plain_text_is_read_wrapped_at_words() {
    let mut h = Harness::default();
    resize(&mut h, 20, 20);
    h.open("a.txt", "one two three four five\n# not a heading\n");
    h.keys("C-c v");
    assert_eq!(drawn(&h)[..3], ["one two three four", "five", "# not a heading"]);
    h.open("a.rs", "fn main() {}\n");
    h.keys("C-c v");
    assert_eq!(h.message(), "No preview available for Rust");
}

#[test]
fn letters_are_keys_in_a_preview() {
    let mut h = preview(40, 20, "a\n\nb\n");
    assert!(!h.editor.accepts_text(), "変換を通さない");
    h.type_text("nn");
    assert_eq!((h.state().as_str(), h.editor.buffer().read_only), ("a\n\n|b", true));
    assert!(window(&h).mode_line.wrap.is_none());
    assert_eq!(window(&h).mode_line.language, "Markdown Preview");
}

/// 文字のキーは操作に使うので、書き換えられるようにはしない。中身が届く前も同じ。
#[test]
fn a_preview_is_never_typed_into() {
    let mut h = Harness::default();
    h.open("a.md", "# a\n");
    h.hold = true;
    h.keys("C-c v");
    assert!(!h.editor.accepts_text() && h.text().is_empty());
    h.command("read-only-mode");
    assert_eq!((h.message(), h.editor.buffer().read_only), ("Not available in a list", true));
    h.keys("q");
    assert_eq!(h.editor.buffer().name, "a.md");
}

/// 手で送ったプレビューは、窓の大きさが変わっても、そこを見せ続ける。
#[test]
fn a_preview_scrolled_by_hand_stays_when_the_window_changes() {
    let mut h = beside(&long());
    let id = other(&h).id;
    let _ = h.send(Input::Scroll { window: id, rows: 40. });
    let before = other(&h).rows[0].text.clone();
    for (width, height) in [(90, 20), (140, 30), (120, 20)] {
        resize(&mut h, width, height);
        assert_eq!(other(&h).rows[0].text, before, "{width} {height}");
    }
}
