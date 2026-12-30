//! 拡張と AI エージェントのための受け口。

use editor::{Edits, Effect, HostEvent, Input, Invocation, Outcome, Request};
use testkit::Harness;

fn invoke(h: &mut Harness, name: &str) -> Invocation {
    h.keys("M-x").type_text(name).keys("Enter");
    match h.effects.pop() {
        Some(Effect::Invoke(i)) => i,
        other => panic!("{other:?}"),
    }
}

fn harness(marked: &str) -> Harness {
    let mut h = Harness::new(marked);
    h.editor.register_command("shout".into(), "Uppercase the region".into()).expect("new name");
    h
}

fn seq(h: &Harness) -> u64 {
    h.editor.buffer().log().seq()
}

fn reply(h: &mut Harness, i: &Invocation, edits: Vec<(std::ops::Range<usize>, String)>) {
    let edits = Edits { request: i.request, buffer: i.buffer, seq: i.seq, edits };
    let _ = h.send(Input::Host(HostEvent::Edits(edits)));
}

/// 最後の編集を断った理由。
fn refusal(h: &mut Harness) -> String {
    match h.effects.pop() {
        Some(Effect::Edited(_, Err(reason))) => reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_added_command_works_like_a_built_in_one() {
    let mut h = harness("a ¦bc| d");
    let i = invoke(&mut h, "shout");
    let range = i.selection.clone().expect("region");
    assert_eq!((i.command, i.text.slice(range.clone()).as_ref()), ("shout", "bc"));
    reply(&mut h, &i, vec![(range, "BC!".into())]);
    assert_eq!(h.state(), "a BC!| d");
    h.keys("C-/");
    assert_eq!(h.text(), "a bc d");
}

#[test]
fn built_in_commands_cannot_be_replaced() {
    let mut h = harness("|");
    assert!(h.editor.register_command("undo".into(), "x".into()).is_err());
    assert!(h.editor.register_command("shout".into(), "x".into()).is_err());
}

#[test]
fn several_edits_are_one_undo() {
    let mut h = harness("|a b c");
    let i = invoke(&mut h, "shout");
    reply(&mut h, &i, vec![(4..5, "C".into()), (0..1, "AA".into())]);
    assert_eq!(h.text(), "AA b C");
    h.keys("C-/");
    assert_eq!(h.text(), "a b c");
}

#[test]
fn typing_meanwhile_is_kept() {
    let mut h = harness("|one two");
    let i = invoke(&mut h, "shout");
    h.type_text("zero ");
    reply(&mut h, &i, vec![(4..7, "TWO".into())]);
    assert_eq!(h.text(), "zero one TWO");
}

#[test]
fn a_conflicting_edit_is_refused() {
    let mut h = harness("one tw|o");
    let i = invoke(&mut h, "shout");
    h.type_text("X");
    reply(&mut h, &i, vec![(4..7, "TWO".into()), (0..3, "ONE".into())]);
    assert_eq!((h.text(), refusal(&mut h)), ("one twXo".into(), "The same text was edited meanwhile".into()));
}

#[test]
fn bad_edits_are_refused() {
    let mut h = harness("|abc");
    let i = invoke(&mut h, "shout");
    reply(&mut h, &i, vec![(0..2, "x".into()), (1..3, "y".into())]);
    assert_eq!(refusal(&mut h), "The edits overlap");
    reply(&mut h, &i, vec![(0..99, "x".into())]);
    assert_eq!(
        (h.text(), refusal(&mut h)),
        ("abc".into(), "An edit is outside the buffer or splits a character".into())
    );
    h.keys("C-x C-q");
    reply(&mut h, &i, vec![(0..1, "x".into())]);
    assert_eq!(refusal(&mut h), "Buffer is read-only");
}

#[test]
fn a_buffer_in_the_background_can_be_edited() {
    let mut h = harness("|abc");
    let i = invoke(&mut h, "shout");
    h.open("two.txt", "2|");
    reply(&mut h, &i, vec![(0..1, "A".into())]);
    assert_eq!(h.text(), "2");
    h.keys("C-x b Enter");
    assert_eq!(h.text(), "Abc");
}

#[test]
fn edits_from_outside_leave_the_user_alone() {
    let mut h = Harness::new(&format!("a¦bc|\n{}", "x\n".repeat(200)));
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows: 50. });
    let top = h.frame().windows[0].rows[0].line;
    let buffer = h.editor.view().buffer;
    let edits = vec![(0..0, "new\n".to_owned()), (300..300, "far".to_owned())];
    let _ = h.send(Input::Host(HostEvent::Edits(Edits { request: Request(0), buffer, seq: seq(&h), edits })));
    assert!(h.state().starts_with("new\na¦bc|\n"), "選択はそのまま");
    assert_eq!(h.frame().windows[0].rows[0].line, top + 1, "見ている所もそのまま");
}

#[test]
fn an_edit_that_splits_a_character_is_refused() {
    let mut h = Harness::new("あ|い");
    let buffer = h.editor.view().buffer;
    let edits = vec![(1..3, String::new())];
    let _ = h.send(Input::Host(HostEvent::Edits(Edits { request: Request(0), buffer, seq: seq(&h), edits })));
    assert_eq!(h.text(), "あい");
}

/// 問い合わせ置換の途中に手前が変わっても、見せている一致だけを置き換える。
#[test]
fn a_query_replace_follows_outside_edits() {
    let mut h = Harness::new("|foo bar foo");
    h.keys("M-%").type_text("foo").keys("Enter").type_text("X").keys("Enter n");
    let buffer = h.editor.view().buffer;
    let edits = vec![(0..0, "12345 ".to_owned())];
    let _ = h.send(Input::Host(HostEvent::Edits(Edits { request: Request(0), buffer, seq: seq(&h), edits })));
    h.keys("y");
    assert_eq!(h.text(), "12345 foo bar X");
}

#[test]
fn yank_pop_does_not_undo_somebody_elses_edit() {
    let mut h = Harness::new("|a b\n");
    h.keys("M-d M-d C-y");
    let buffer = h.editor.view().buffer;
    let end = h.text().len();
    let _ = h.send(Input::Host(HostEvent::Edits(Edits {
        request: Request(0),
        buffer,
        seq: seq(&h),
        edits: vec![(end..end, "ai".into())],
    })));
    h.keys("M-y");
    assert!(h.text().ends_with("ai"));
}

fn call(h: &mut Harness, name: &str, args: &[&str]) -> Outcome {
    h.editor.call(name, args.iter().map(|&a| a.to_owned()).collect(), &mut h.host)
}

#[test]
fn a_call_does_what_the_command_does() {
    let mut h = Harness::new("|one\ntwo\n");
    assert_eq!(call(&mut h, "goto-line", &["2"]), Outcome::Done(None));
    assert_eq!(h.state(), "one\n|two\n");
    assert!(matches!(call(&mut h, "no-such-command", &[]), Outcome::Failed(_)));
}

#[test]
fn a_call_never_touches_what_the_user_is_doing() {
    for keys in ["M-x", "C-s", "C-x", "C-u", "C-q", "M-%"] {
        let mut h = Harness::new("|one two\n");
        h.keys(keys);
        let before = (h.state(), h.editor.prompt().map(|(l, s)| (l.to_owned(), s)));
        assert_eq!(call(&mut h, "kill-line", &[]), Outcome::Busy, "{keys}");
        assert_eq!(before, (h.state(), h.editor.prompt().map(|(l, s)| (l.to_owned(), s))), "{keys}");
    }
}

#[test]
fn a_call_asks_nothing_and_leaves_no_question() {
    let mut h = Harness::new("|one\n");
    for name in ["goto-line", "execute-extended-command", "isearch-forward"] {
        assert!(matches!(call(&mut h, name, &[]), Outcome::Failed(_)), "{name}");
        assert_eq!((h.editor.prompt(), h.editor.is_searching()), (None, false), "{name}");
    }
}

#[test]
fn a_call_between_kills_does_not_split_them() {
    let mut h = Harness::new("|one\ntwo\n");
    h.keys("C-k");
    call(&mut h, "recenter", &[]);
    h.keys("C-k");
    assert_eq!(h.editor.kill_ring().current().map(|k| k.text.as_str()), Some("one\n"));
}

#[test]
fn a_call_works_on_the_text_even_from_a_sidebar() {
    let mut h = Harness::new("|one\n");
    h.command("toggle-kill-ring-sidebar");
    let panel = h.window();
    call(&mut h, "insert-datetime", &[]);
    assert_eq!(h.window(), panel, "選んでいた所に戻る");
    assert!(h.editor.buffers().any(|(_, b)| b.name == "test.txt" && b.text().len() > 4));
}
