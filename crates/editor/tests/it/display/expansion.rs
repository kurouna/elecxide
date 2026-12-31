//! 切れた行の全体を見せる。元: elecxzy `keybinds/BasicCommands.test.ts` の `show-line-expansion`

use std::time::Duration;

use editor::{Action, Input, TextMeasure};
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
