//! 読み上げるソフトに渡す言葉。

use editor::{Effect, Reply, Task};
use settings::Settings;
use testkit::{Harness, root};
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
    assert_eq!((line, note), (String::new(), "classic".into()));
    h.type_text("nor");
    assert_eq!((speech(&h).1, speech(&h).2), ("nor".into(), "nord".into()));
}

/// 印が出ている間は、どこに打っていても、いつでも読み直せる。
#[test]
fn a_waiting_agent_is_read_with_the_place() {
    let settings = Settings { agent_folders: vec![root()], ..Settings::default() };
    let mut h = Harness::with_settings(settings);
    h.open("a.rs", "|");
    h.command("toggle-agent-sidebar").command("toggle-agent-sidebar");
    assert_eq!(speech(&h).0, "a.rs", "働いていることは、添えない");
    let start = |e: &Effect| if let Effect::Start(r, Task::Agent { .. }) = e { Some(*r) } else { None };
    let request = h.effects.iter().find_map(start).expect("an agent");
    h.answer_to(request, Reply::Ended(Ok(())), true);
    assert_eq!(speech(&h).0, "a.rs, Claude exited");
    h.type_text("x");
    assert_eq!((speech(&h).0, speech(&h).2), ("a.rs, Claude exited".into(), String::new()));
    h.command("toggle-undo-sidebar");
    assert!(speech(&h).0.ends_with(", Claude exited"), "{:?}", speech(&h));
    h.keys("M-x");
    assert!(!speech(&h).0.contains("Claude"));
    h.keys("C-g");
    assert!(speech(&h).0.ends_with(", Claude exited"));
}

/// 名前の無い所で、区切りから読み始めない。
#[test]
fn a_notice_without_a_place_has_no_gap() {
    let notice =
        editor::Notice { command: "x", text: "Claude exited".into(), is_vital: true, is_spoken: true };
    let mut frame = Harness::new("|").frame();
    frame.windows.iter_mut().for_each(|w| w.is_active = false);
    frame.notice = Some(notice);
    assert_eq!(Speech::of(&frame).place, "Claude exited");
}
