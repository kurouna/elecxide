//! 読み上げるソフトに渡す言葉。

use testkit::Harness;
use ui_gpui::speech::Speech;

fn speech(h: &Harness) -> (String, String, String) {
    let Speech { place, line, note } = Speech::of(&h.frame());
    (place, line, note)
}

fn words(place: &str, line: &str, note: &str) -> (String, String, String) {
    (place.into(), line.into(), note.into())
}

#[test]
fn the_line_at_the_cursor_is_read() {
    let mut h = Harness::new("|one\n日本");
    assert_eq!(speech(&h), words("test.txt", "one", ""));
    h.keys("C-n");
    assert_eq!(speech(&h).1, "日本");
    h.command("get-tab-width");
    assert_eq!(speech(&h).2, "Tab width: 4");
}

#[test]
fn the_chosen_candidate_is_read() {
    let mut h = Harness::new("|");
    h.command("set-theme");
    let (place, line, note) = speech(&h);
    assert!(place.starts_with("Theme"));
    assert_eq!((line, note), (String::new(), "slate-dark".into()));
    h.type_text("nor");
    assert_eq!((speech(&h).1, speech(&h).2), ("nor".into(), "nord".into()));
}
