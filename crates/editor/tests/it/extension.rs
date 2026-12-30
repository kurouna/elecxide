//! 拡張と AI エージェントのための受け口。

use editor::{Edits, Effect, HostEvent, Input, Invocation};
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
    let edits = Edits { buffer: i.buffer, seq: i.seq, edits };
    let _ = h.send(Input::Host(HostEvent::Edits(edits)));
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
    assert_eq!((h.text().as_str(), h.message()), ("one twXo", "The same text was edited meanwhile"));
}

#[test]
fn bad_edits_are_refused() {
    let mut h = harness("|abc");
    let i = invoke(&mut h, "shout");
    reply(&mut h, &i, vec![(0..2, "x".into()), (1..3, "y".into())]);
    assert_eq!(h.message(), "The edits overlap");
    reply(&mut h, &i, vec![(0..99, "x".into())]);
    assert_eq!(
        (h.text().as_str(), h.message()),
        ("abc", "An edit is outside the buffer or splits a character")
    );
    h.keys("C-x C-q");
    reply(&mut h, &i, vec![(0..1, "x".into())]);
    assert_eq!(h.message(), "Buffer is read-only");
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
    let _ = h.send(Input::Host(HostEvent::Edits(Edits { buffer, seq: seq(&h), edits })));
    assert!(h.state().starts_with("new\na¦bc|\n"), "選択はそのまま");
    assert_eq!(h.frame().windows[0].rows[0].line, top + 1, "見ている所もそのまま");
}

#[test]
fn an_edit_that_splits_a_character_is_refused() {
    let mut h = Harness::new("あ|い");
    let buffer = h.editor.view().buffer;
    let edits = vec![(1..3, String::new())];
    let _ = h.send(Input::Host(HostEvent::Edits(Edits { buffer, seq: seq(&h), edits })));
    assert_eq!(h.text(), "あい");
}

/// 問い合わせ置換の途中に手前が変わっても、見せている一致だけを置き換える。
#[test]
fn a_query_replace_follows_outside_edits() {
    let mut h = Harness::new("|foo bar foo");
    h.keys("M-%").type_text("foo").keys("Enter").type_text("X").keys("Enter n");
    let buffer = h.editor.view().buffer;
    let edits = vec![(0..0, "12345 ".to_owned())];
    let _ = h.send(Input::Host(HostEvent::Edits(Edits { buffer, seq: seq(&h), edits })));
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
        buffer,
        seq: seq(&h),
        edits: vec![(end..end, "ai".into())],
    })));
    h.keys("M-y");
    assert!(h.text().ends_with("ai"));
}
