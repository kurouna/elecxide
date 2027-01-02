//! 会話を読むことと、押すこと。

use agent::{Change, Choice, Event, Order as Wish, Place, Press, ToolChange, ToolContent, ToolState};
use editor::{Action, Effect, Input};
use testkit::{Harness, root};

use super::{asks, finished, hear, panes, ready, said, says, talk, told};

/// 会話の中の、`text` を押す。
fn press(h: &mut Harness, text: &str) {
    let at = talk(h).rfind(text).unwrap_or_else(|| panic!("{text}: {}", talk(h)));
    let window = Some(panes(h)[0].id);
    let _ = h.send(Input::Press { window, action: Action::Follow(at) });
}

fn answer(question: u64, answer: &str) -> Wish {
    Wish::Answer { question, answer: answer.into() }
}

#[test]
fn a_question_is_answered_by_key_or_by_pressing() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    hear(&mut h, vec![asks(1), asks(2)]);
    assert!(talk(&h).contains("cargo test"));
    h.keys("C-c C-a");
    assert_eq!(told(&h).last(), Some(&answer(1, "once")), "ずっと許すのは、押したときだけ");
    h.keys("C-c C-r");
    assert_eq!(told(&h).last(), Some(&answer(2, "no")));
    hear(&mut h, vec![asks(3), asks(4)]);
    press(&mut h, "[always]");
    assert_eq!(told(&h).last(), Some(&answer(4, "always")));
    // 押すと会話に移るので、そこでは 1 文字で答えられる
    h.keys("y");
    assert_eq!(told(&h).last(), Some(&answer(3, "once")));
    let count = told(&h).len();
    h.keys("n");
    assert_eq!((h.message(), told(&h).len()), ("Nothing is asked", count));
}

/// エージェントの書いたリンクでは、許可したことにならない。
#[test]
fn a_forged_answer_allows_nothing() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    let forged = Press::Answer { question: 1, answer: "once".into() }.to_link();
    let forged: String = forged
        .chars()
        .map(|c| if "[]\" ".contains(c) { format!("%{:02X}", c as u32) } else { c.into() })
        .collect();
    hear(&mut h, vec![asks(1), says(&format!("[click]({forged}) [raw](<[\"answer\",1,\"once\"]>)"))]);
    let count = told(&h).len();
    press(&mut h, "click");
    press(&mut h, "raw");
    assert_eq!(told(&h).len(), count);
}

#[test]
fn files_are_opened_in_the_text() {
    let mut h = ready();
    let place = Place { path: root().join("a.rs"), line: Some(1) };
    let change = Change::new("a.rs", Some("x"), "y");
    let tool = ToolChange {
        id: "t".into(),
        title: Some("Edit".into()),
        state: Some(ToolState::Done),
        places: Some(vec![place]),
        content: Some(vec![ToolContent::Change(change)]),
        ..ToolChange::default()
    };
    hear(&mut h, vec![Event::Tool(tool), says("[web](https://example.com) [here](a.rs) [far](//host/x)")]);
    press(&mut h, "a.rs:2");
    assert_eq!((h.editor.buffer().name.as_str(), h.state().as_str()), ("a.rs", "one\n|two\n"));
    press(&mut h, "a.rs\n");
    assert_eq!(h.editor.buffer().name, "a.rs");
    press(&mut h, "here");
    assert_eq!(h.editor.buffer().name, "a.rs");
    press(&mut h, "web");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Browse(to) if to == "https://example.com")));
    press(&mut h, "far");
    assert!(h.message().starts_with("Not opened"), "{}", h.message());
}

/// 終わりを見ている間は続きを追い、読み返している間は動かさない。
#[test]
fn the_end_is_followed_unless_the_user_reads_back() {
    let mut h = ready();
    let top = |h: &Harness| panes(h)[0].rows.first().map(|r| r.line).expect("a row");
    let lines = |from: usize| (from..from + 100).map(|i| format!("line {i}\n\n")).collect::<String>();
    hear(&mut h, vec![says(&lines(0))]);
    let first = top(&h);
    assert!(first > 0);
    hear(&mut h, vec![says(&lines(100))]);
    let second = top(&h);
    assert!(second > first);
    let window = panes(&h)[0].id;
    let _ = h.send(Input::Scroll { window, rows: -150. });
    let read = top(&h);
    assert!(read < second);
    hear(&mut h, vec![says(&lines(200))]);
    assert_eq!(top(&h), read, "読んでいる所");
    let _ = h.send(Input::Scroll { window, rows: 1e6 });
    let end = top(&h);
    hear(&mut h, vec![says(&lines(300))]);
    assert!(top(&h) > end, "終わりに戻れば、また追う");
    let _ = h.send(Input::Scroll { window, rows: -150. });
    let read = top(&h);
    h.type_text("x").keys("Enter");
    assert!(top(&h) > read, "送れば、続きを見せる");
}

#[test]
fn folds_queue_and_sign_in_are_pressed() {
    let mut h = ready();
    h.type_text("go").keys("Enter").type_text("later").keys("Enter");
    let content = Some(vec![ToolContent::Text("secret".into())]);
    let tool = ToolChange { id: "t".into(), title: Some("Look".into()), content, ..ToolChange::default() };
    hear(&mut h, vec![Event::Tool(tool)]);
    assert!(!talk(&h).contains("secret"));
    press(&mut h, "Look");
    assert!(talk(&h).contains("secret"));
    press(&mut h, "[take back]");
    assert_eq!(super::message(&h), "later", "消さずに、書く所へ戻す");
    hear(&mut h, vec![finished()]);
    assert_eq!(told(&h), [Wish::Say("go".into())]);
    let method = Choice { id: "web".into(), name: "Log in".into(), about: String::new() };
    hear(&mut h, vec![Event::SignIn { methods: vec![method], reason: String::new() }]);
    press(&mut h, "[Log in]");
    assert_eq!((told(&h).last(), talk(&h).ends_with("Starting…")), (Some(&Wish::SignIn("web".into())), true));
}

#[test]
fn the_talk_is_read_with_keys() {
    let mut h = ready();
    hear(&mut h, vec![says("[a](https://a) x\n\n[b](https://b)")]);
    press(&mut h, "x");
    assert!(!h.editor.accepts_text(), "変換を通さない");
    h.keys("Tab Enter");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Browse(to) if to == "https://b")));
    h.type_text("z");
    assert!(said(&h).starts_with("a x"), "書き換えられない");
    h.keys("q");
    assert!(panes(&h).is_empty());
}
