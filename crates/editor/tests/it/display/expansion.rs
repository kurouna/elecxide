//! 切れた行の全体を見せる。元: elecxzy `keybinds/BasicCommands.test.ts` の `show-line-expansion`

use std::time::Duration;

use editor::{Action, Edits, HostEvent, Input, Request, TextMeasure};
use proptest::prelude::*;
use testkit::Harness;

fn shown(h: &Harness) -> Option<Vec<String>> {
    h.editor.popup().map(|popup| popup.items)
}

fn press(h: &mut Harness, line: usize) {
    let window = Some(h.window());
    let _ = h.send(Input::Press { window, action: Action::Expand(line) });
}

#[test]
fn the_key_shows_and_hides_the_line() {
    let long = "abc ".repeat(40) + "end";
    let mut h = Harness::new(&format!("|{long}\nnext"));
    h.keys("C-;");
    let rows = shown(&h).expect("shown");
    assert!(rows.len() > 1 && rows.iter().all(|row| h.host.width(row) <= 80.), "{rows:?}");
    assert_eq!(rows.concat(), long);
    h.keys("C-;");
    assert_eq!(shown(&h), None);
    h.keys("C-;");
    assert!(shown(&h).is_some(), "もう 1 度押せば、また出る");
    h.keys("C-f");
    assert_eq!(shown(&h), None, "次のキーで消える");
}

#[test]
fn the_region_is_shown_instead_of_the_line() {
    let mut h = Harness::new("a¦b\n\tc|d");
    h.keys("C-;");
    assert_eq!(shown(&h), Some(vec!["b".into(), format!("{}c", " ".repeat(h.editor.settings().tab_width))]));
}

#[test]
fn an_empty_line_has_nothing_to_show() {
    let mut h = Harness::new("a\n|\nb");
    h.keys("C-;");
    assert_eq!((shown(&h), h.message()), (None, "Line is empty"));
}

#[test]
fn pressing_the_mark_goes_to_the_line() {
    let mut h = Harness::new("on|e\ntwo\nthree");
    press(&mut h, 0);
    assert_eq!((shown(&h), h.state().as_str()), (Some(vec!["one".into()]), "on|e\ntwo\nthree"));
    press(&mut h, 1);
    assert_eq!((shown(&h), h.state().as_str()), (Some(vec!["two".into()]), "one\n|two\nthree"));
    press(&mut h, 1);
    assert_eq!(shown(&h), None);
    press(&mut h, 99);
    assert_eq!(shown(&h), Some(vec!["three".into()]));
}

#[test]
fn a_huge_line_shows_only_its_head() {
    let mut h = Harness::new(&format!("|{}", "x".repeat(20_000_000)));
    stopwatch::within(Duration::from_millis(100), || _ = h.keys("C-;"));
    let rows = shown(&h).expect("shown");
    assert!(rows.len() < 24 && rows.last().is_some_and(|row| row == "…"), "{}", rows.len());
}

/// 同じファイルを 2 つのペインで見ていても、押した所のものを見せる。
#[test]
fn the_same_line_of_another_pane_is_another_line() {
    let mut h = Harness::new("|one\ntwo");
    h.open("b.txt", "|uno\ndos");
    h.keys("C-x 2 C-x b Enter");
    let windows: Vec<_> = h.frame().windows.iter().map(|w| w.id).collect();
    let mut texts = Vec::new();
    for window in &windows {
        let _ = h.send(Input::Press { window: Some(*window), action: Action::Expand(1) });
        texts.push(shown(&h));
    }
    assert!(texts.iter().all(Option::is_some) && texts[0] != texts[1], "{texts:?}");
}

/// 裏で本文が変われば、もう古い。
#[test]
fn an_edit_from_outside_hides_it() {
    let mut h = Harness::new("|one");
    h.keys("C-;");
    let id = h.editor.view().buffer;
    let seq = h.editor.buffer().log().seq();
    let edits = vec![(0..3, "two".to_owned())];
    let _ = h.send(Input::Host(HostEvent::Edits(Edits { request: Request(0), buffer: id, seq, edits })));
    assert_eq!((h.text().as_str(), shown(&h)), ("two", None));
}

/// タブは何文字分にもなるので、長さだけで切ると、見せない段まで作ることになる。
#[test]
fn many_tabs_are_not_folded_in_vain() {
    let mut h = Harness::new(&format!("|{}", "\t".repeat(1_000_000)));
    let before = h.host.measured.get();
    stopwatch::within(Duration::from_millis(20), || _ = h.keys("C-;"));
    let measured = h.host.measured.get() - before;
    assert!(measured < 200, "見せない段まで {measured} 回測った");
    assert!(shown(&h).is_some_and(|rows| rows.len() < 24));
}

/// カーソルの上か下に、必ず入る高さにする。今いる行は隠さない。
#[test]
fn it_is_lower_than_half_of_the_window() {
    let mut h = Harness::new(&format!("|{}", "x".repeat(20_000)));
    h.keys("C-;");
    let rows = shown(&h).expect("shown").len();
    assert!((5..=11).contains(&rows), "24 段のウィンドウに {rows} 段");
}

proptest! {
    #[test]
    fn nothing_is_lost(line in "[a-zあ-ん👨‍👩‍👧e\u{301}]{1,400}") {
        let mut h = Harness::new(&format!("|{line}"));
        h.keys("C-;");
        let rows = shown(&h).expect("shown");
        prop_assert!(rows.iter().all(|row| h.host.width(row) <= 80.));
        prop_assert_eq!(rows.concat(), line);
    }
}
