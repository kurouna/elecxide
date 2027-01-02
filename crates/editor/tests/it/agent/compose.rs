//! 依頼を書いて送ること。

use agent::{Event, Order as Wish};
use editor::{Effect, Input, Task};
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

/// `text` の、`after` バイト目の所の点。
fn point(h: &Harness, pane: usize, text: &str, after: usize) -> (f32, f32) {
    let w = &panes(h)[pane];
    let of = |(n, row): (usize, &editor::Row)| row.text.find(text).map(|at| (n, at));
    // 桁の境目ちょうどは、丸めの誤差でどちらにもなる
    let (row, at) = w.rows.iter().enumerate().find_map(of).expect(text);
    let y = w.body.y + w.edge + (row as f32 - w.hidden + 0.5) * w.line_height;
    (w.rect.x + w.gutter + (at + after) as f32 + 0.1, y)
}

fn click(h: &mut Harness, pane: usize, (x, y): (f32, f32), extend: bool, clicks: usize) {
    let window = panes(h)[pane].id;
    let _ = h.send(Input::Click { window, x, y, extend, clicks });
}

/// 会話も依頼も文章なので、本文と同じようにマウスで選べる。一覧のように、行を押すものではない。
#[test]
fn text_of_the_panes_is_selected_with_the_mouse() {
    for pane in [0, 1] {
        let mut h = ready();
        hear(&mut h, vec![says("alpha beta gamma"), finished()]);
        h.type_text("alpha beta gamma").keys("C-a");
        let copied = |h: &mut Harness| {
            h.command("kill-ring-save");
            h.host.clipboard.take().unwrap_or_default()
        };
        let (from, to) = (point(&h, pane, "alpha beta", 6), point(&h, pane, "alpha beta", 10));
        click(&mut h, pane, from, false, 1);
        let window = panes(&h)[pane].id;
        let _ = h.send(Input::Drag { window, x: to.0, y: to.1 });
        let _ = h.send(Input::Release);
        assert_eq!(copied(&mut h), "beta", "{pane}: 引く");
        click(&mut h, pane, from, false, 2);
        let _ = h.send(Input::Release);
        assert_eq!(copied(&mut h), "beta", "{pane}: 2 度押す");
        click(&mut h, pane, from, false, 1);
        let _ = h.send(Input::Release);
        click(&mut h, pane, to, true, 1);
        assert_eq!(copied(&mut h), "beta", "{pane}: Shift を押しながら");
    }
    // 終わりの行より下を押すと、終わりに移る
    let mut h = ready();
    h.type_text("ab").keys("C-a");
    let w = panes(&h).remove(1);
    click(&mut h, 1, (w.body.x + w.body.width / 2., w.body.y + w.body.height - 0.1), false, 1);
    h.type_text("c");
    assert_eq!(message(&h), "abc");
}

/// 依頼を書いて戻ってきたら、その前に本文へ打ったものとは、別に取り消せる。
#[test]
fn typing_on_both_sides_is_undone_apart() {
    let mut h = ready();
    let text = h.editor.windows().target();
    let go = |h: &mut Harness, pane: Option<usize>| {
        let w = h.frame().windows.into_iter().find(|w| pane.map_or(w.id == text, |n| w.id == panes(h)[n].id));
        let w = w.expect("a pane");
        let x = w.rect.x + w.gutter + w.rows[0].text.len() as f32;
        let _ = h.send(Input::Click { window: w.id, x, y: w.body.y + w.edge, extend: false, clicks: 1 });
        let _ = h.send(Input::Release);
    };
    let body = |h: &Harness| {
        let view = h.editor.windows().view(text).expect("a view");
        h.editor.buffer_of(view.buffer).expect("a buffer").text().to_string()
    };
    go(&mut h, None);
    h.type_text("x");
    go(&mut h, Some(1));
    h.type_text("m");
    go(&mut h, None);
    h.type_text("y");
    assert_eq!(body(&h), "onexy\ntwo\n");
    h.keys("C-/");
    assert_eq!(body(&h), "onex\ntwo\n");
    go(&mut h, Some(1));
    h.type_text("n").keys("C-/");
    assert_eq!(message(&h), "m");
}
