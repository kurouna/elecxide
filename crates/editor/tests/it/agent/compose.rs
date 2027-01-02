//! 依頼を書いて送ること。

use agent::{Event, Order as Wish};
use editor::{Effect, Task};
use testkit::Harness;

use super::{asks, finished, hear, message, panes, ready, said, says, talk, told, trusting};

fn say(text: &str) -> Wish {
    Wish::Say(text.into())
}

#[test]
fn control_m_sends_too() {
    let mut h = ready();
    h.type_text("go").keys("C-m");
    assert_eq!((told(&h), message(&h)), (vec![say("go")], String::new()));
}

#[test]
fn enter_sends_and_shift_enter_breaks_the_line() {
    let mut h = ready();
    h.keys("Enter");
    assert_eq!((h.message(), told(&h).len()), ("Type a message first", 0));
    h.type_text("one").keys("S-Enter").type_text("two").keys("C-j").type_text("三").keys("Enter");
    assert_eq!((told(&h), message(&h).as_str()), (vec![say("one\ntwo\n三")], ""));
    assert_eq!(said(&h), "one\ntwo\n三\n\nWorking…");
    hear(&mut h, vec![says("# Done\n\nok"), finished()]);
    assert_eq!(said(&h), "one\ntwo\n三\n\nDone\n\nok");
}

/// 仕事の途中に送ったものは、終わってから順に届く。
#[test]
fn messages_wait_for_their_turn() {
    let mut h = ready();
    for text in ["a", "b", "c"] {
        h.type_text(text).keys("Enter");
    }
    assert_eq!(told(&h), [say("a")]);
    assert_eq!(said(&h), "a\n\nNext  [take back]\n\nb\n\nNext  [take back]\n\nc\n\nWorking…");
    hear(&mut h, vec![finished()]);
    assert_eq!(told(&h), [say("a"), say("b")]);
    hear(&mut h, vec![finished(), finished()]);
    assert_eq!(told(&h), [say("a"), say("b"), say("c")]);
}

/// 起きるのを待たずに送れる。
#[test]
fn what_is_sent_early_waits_for_the_agent() {
    let mut h = trusting();
    h.command(super::TOGGLE).type_text("early").keys("Enter");
    assert_eq!(told(&h), []);
    hear(&mut h, vec![Event::Ready]);
    assert_eq!(told(&h), [say("early")]);
}

#[test]
fn stopping_gives_back_what_was_waiting() {
    let mut h = ready();
    h.command("agent-stop");
    assert_eq!(h.message(), "The agent is not doing anything");
    h.type_text("a").keys("Enter").type_text("b").keys("Enter").type_text("c").keys("C-c C-c");
    assert_eq!((told(&h).last(), message(&h).as_str()), (Some(&Wish::Stop), "b\n\nc"));
    assert!(talk(&h).ends_with("Stopping…"));
    // 聞かなければ、もう 1 度で終わらせる
    h.keys("C-c C-c");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == super::started(&h)[0].0)));
    assert_eq!(h.message(), "Ended the agent");
}

#[test]
fn messages_come_back() {
    let mut h = ready();
    h.type_text("one").keys("Enter").type_text("two\n").keys("Enter").type_text("draft");
    h.keys("M-p");
    assert_eq!(message(&h), "two\n");
    h.keys("M-p M-p");
    assert_eq!((message(&h).as_str(), h.message()), ("one", "No earlier line"));
    h.keys("M-n M-n");
    assert_eq!(message(&h), "draft");
}

/// エージェントは、ディスクの上のファイルを見る。
#[test]
fn unsaved_files_are_saved_first() {
    let mut h = trusting();
    h.type_text("!").command(super::TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.type_text("go").keys("Enter");
    assert!(h.editor.prompt().is_some_and(|(label, _)| label.starts_with("Save a.rs first")));
    h.hold = true;
    h.keys("y");
    assert_eq!(told(&h), [], "書き終わるまで送らない");
    h.reply();
    assert_eq!((told(&h), h.disk("a.rs")), (vec![say("go")], "one!\ntwo\n"));

    let mut h = trusting();
    h.type_text("!").command(super::TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.type_text("go").keys("Enter n");
    assert_eq!((told(&h), h.disk("a.rs")), (vec![say("go")], "one\ntwo\n"));
}

#[test]
fn the_region_is_added_to_the_message() {
    let mut h = trusting();
    h.open("src/b.rs", "x\n¦a\n```\n|c\n");
    h.command("agent-add-context");
    assert_eq!(message(&h), "src/b.rs:2-3\n````\na\n```\n````\n");
    assert!(panes(&h)[1].is_active);
    h.keys("C-x o");
    h.open("src/c.rs", "x|");
    h.command("agent-add-context").type_text("look");
    assert!(message(&h).ends_with("````\nsrc/c.rs\nlook"), "{}", message(&h));
    let mut h = trusting();
    h.execute("switch-to-buffer", &["*scratch*"]).command("agent-add-context");
    assert!(h.message().contains("no file"));
}

/// 画面の仕事を待たせず、続けて届いても、並べるのは 1 つずつ。
#[test]
fn it_is_laid_out_one_at_a_time() {
    let mut h = ready();
    let count =
        |h: &Harness| h.held.iter().filter(|e| matches!(e, Effect::Start(_, Task::Typeset { .. }))).count();
    h.hold = true;
    for text in ["a", "b", "c"] {
        hear(&mut h, vec![says(text)]);
    }
    assert_eq!(count(&h), 1);
    h.reply_once();
    assert_eq!((count(&h), said(&h).as_str()), (1, "a"));
    h.reply();
    assert_eq!(said(&h), "abc");
}

#[test]
fn typing_there_edits_nothing_else() {
    let mut h = ready();
    h.type_text("q w").keys("C-a C-k C-y C-y");
    assert_eq!(message(&h), "q wq w");
    h.keys("C-x C-s");
    hear(&mut h, vec![asks(1)]);
    assert_eq!(h.disk("a.rs"), "one\ntwo\n");
}
