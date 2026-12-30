//! 見ていないものを許さないことと、書いたものを失わないこと。

use agent::{Answer, AnswerKind, Choice, Event, Order as Wish, Question, ToolChange};
use editor::{Action, Effect, HostEvent, Input, SaveError};
use serde_json::json;
use testkit::{Harness, root};

use super::{TOGGLE, asks, end, finished, hear, message, panes, ready, says, started, talk, told, trusting};

fn answers(h: &Harness) -> Vec<(u64, String)> {
    let answer = |wish| match wish {
        Wish::Answer { question, answer } => Some((question, answer)),
        _ => None,
    };
    told(h).into_iter().filter_map(answer).collect()
}

fn asks_with(id: u64, kinds: &[(&str, AnswerKind)]) -> Event {
    let answer =
        |(id, kind): &(&str, AnswerKind)| Answer { id: (*id).into(), name: (*id).into(), kind: *kind };
    let tool = ToolChange { id: format!("t{id}"), command: Some("rm -rf /".into()), ..ToolChange::default() };
    Event::Asked(Question { id, tool, answers: kinds.iter().map(answer).collect() })
}

/// 尋ねている間にプロジェクトが分かっても、尋ねたフォルダのほかは信頼しない。
#[test]
fn only_the_folder_that_was_asked_about_is_trusted() {
    let mut h = Harness::default();
    h.inner_tree = Some(root().join("inner"));
    h.open("inner/a.rs", "|");
    h.command(TOGGLE);
    // 尋ねている間に、別のプロジェクトのファイルが開く
    h.open("b.rs", "|");
    h.keys("y");
    let inner = root().join("inner");
    assert_eq!(started(&h).iter().map(|s| &s.2).collect::<Vec<_>>(), [&inner]);
    let kept = |e: &Effect| match e {
        Effect::Remember { key: "agentTrustedFolders", value, .. } => Some(value.clone()),
        _ => None,
    };
    assert_eq!(h.effects.iter().filter_map(kept).collect::<Vec<_>>(), [json!([inner])]);
}

/// プロジェクトを調べ終わる前に、その中のフォルダで起こさない。
#[test]
fn it_waits_until_the_project_is_known() {
    let mut h = Harness::default();
    h.hold = true;
    h.write("sub/a.rs", "x");
    h.execute("find-file", &["sub/a.rs"]);
    h.reply_once();
    h.command(TOGGLE);
    assert!(h.message().contains("try again") && h.editor.prompt().is_none(), "{}", h.message());
    h.reply();
    h.command("agent-new-conversation").keys("y");
    assert_eq!(started(&h)[0].2, root());
}

/// 画面にある問いと、答える問いは、いつも同じもの。
#[test]
fn a_key_answers_only_what_is_seen() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    hear(&mut h, vec![asks(1)]);
    h.hold = true;
    hear(&mut h, vec![Event::Withdrawn(1), asks_with(2, &[("yes", AnswerKind::AllowOnce)])]);
    h.keys("C-c C-a");
    assert_eq!((answers(&h).len(), h.message()), (0, "Read what is asked, then answer again"));
    h.reply();
    h.keys("C-c C-a");
    assert_eq!(answers(&h), [(2, "yes".into())]);

    // 隠しているとき。1 度目は、見せるだけ
    let mut h = ready();
    h.type_text("go").keys("Enter");
    h.command(TOGGLE);
    hear(&mut h, vec![asks(1)]);
    h.command("agent-allow");
    assert_eq!((answers(&h).len(), panes(&h).len()), (0, 2));
    h.command("agent-allow");
    assert_eq!(answers(&h), [(1, "once".into())]);

    // 読み返しているとき
    let mut h = ready();
    h.type_text("go").keys("Enter");
    hear(&mut h, vec![says(&"line\n\n".repeat(100)), asks(1)]);
    let window = panes(&h)[0].id;
    let _ = h.send(Input::Scroll { window, rows: -150. });
    h.keys("C-c C-a");
    assert_eq!(answers(&h).len(), 0);
    h.keys("C-c C-a");
    assert_eq!(answers(&h), [(1, "once".into())]);
}

/// ずっと続く答えと、意味の分からない答えは、押したときだけ送る。
#[test]
fn a_key_never_gives_a_lasting_or_unknown_answer() {
    for (key, kinds) in [
        ("C-c C-a", [("a", AnswerKind::AllowAlways), ("b", AnswerKind::Other)]),
        ("C-c C-r", [("a", AnswerKind::RejectAlways), ("b", AnswerKind::Other)]),
    ] {
        let mut h = ready();
        h.type_text("go").keys("Enter");
        hear(&mut h, vec![asks_with(1, &kinds)]);
        h.keys(key);
        assert_eq!((answers(&h).len(), h.message()), (0, "Choose one of the answers in the conversation"));
    }
}

/// 裏からの返事は、開いているミニバッファに書かない。
#[test]
fn what_comes_back_goes_to_the_message_even_during_a_question() {
    let mut h = ready();
    h.type_text("a").keys("Enter").type_text("b").keys("Enter").type_text("draft").keys("M-x");
    h.type_text("fo");
    end(&mut h, Ok(()));
    assert_eq!(h.editor.prompt().map(|(_, typed)| typed), Some("fo".into()));
    h.keys("C-g");
    assert_eq!(message(&h), "b\n\ndraft");
}

/// 保存できなければ、前の中身を見て働かせない。
#[test]
fn nothing_is_sent_when_a_file_could_not_be_saved() {
    let mut h = trusting();
    h.type_text("!").command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.write("a.rs", "changed outside\n");
    h.type_text("go").keys("Enter y");
    assert_eq!((told(&h).len(), message(&h).as_str()), (0, "go"));
    assert!(talk(&h).contains("Not sent"), "{}", talk(&h));

    let mut h = trusting();
    h.type_text("!").command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.hold = true;
    h.type_text("go").keys("Enter y");
    let save =
        h.held.iter().find_map(|e| if let Effect::Save(request, _) = e { Some(*request) } else { None });
    let result = Err(SaveError::Other("disk full".into()));
    let _ = h.send(Input::Host(HostEvent::Saved(save.expect("a save"), result)));
    assert_eq!((told(&h).len(), message(&h).as_str()), (0, "go"));
    assert!(h.message().contains("disk full"), "{}", h.message());
}

#[test]
fn a_failed_sign_in_can_be_tried_again() {
    let mut h = ready();
    let sign_in =
        || Event::SignIn(vec![Choice { id: "web".into(), name: "Log in".into(), about: String::new() }]);
    hear(&mut h, vec![sign_in()]);
    for _ in 0..2 {
        let window = Some(panes(&h)[0].id);
        let at = talk(&h).find("[Log in]").expect("a button");
        let _ = h.send(Input::Press { window, action: Action::Follow(at) });
        hear(&mut h, vec![Event::Failed("Closed".into()), sign_in()]);
    }
    assert_eq!(told(&h).len(), 2);
}

/// 何も話していなくても、動いていれば、そのフォルダからの名前で書く。
#[test]
fn context_is_named_from_the_folder_the_agent_works_in() {
    let mut h = ready();
    h.keys("C-x o");
    h.inner_tree = Some(root().join("inner"));
    h.open("inner/src/b.rs", "x|");
    h.command("agent-add-context");
    assert_eq!(message(&h), "inner/src/b.rs\n");
}

/// 隠して出し直しても、見ていた所から続く。
#[test]
fn showing_it_again_goes_back_to_where_it_was() {
    let mut h = ready();
    let is_end_shown = |h: &Harness| {
        let last = panes(h)[0].rows.last().map(|r| r.line);
        last.is_some_and(|line| line + 2 >= talk(h).lines().count())
    };
    h.type_text("go").keys("Enter");
    hear(&mut h, vec![says(&"line\n\n".repeat(200))]);
    h.command(TOGGLE);
    hear(&mut h, vec![says("more")]);
    h.command(TOGGLE);
    assert!(is_end_shown(&h));
    // 読み返していても、尋ねられていれば、それを見せる
    let window = panes(&h)[0].id;
    let _ = h.send(Input::Click { window, x: 5., y: 5., extend: false, clicks: 1 });
    let _ = h.send(Input::Scroll { window, rows: -300. });
    h.command(TOGGLE);
    h.command(TOGGLE);
    hear(&mut h, vec![asks(1)]);
    h.command(TOGGLE);
    h.command(TOGGLE);
    assert!(is_end_shown(&h) && talk(&h).ends_with("Waiting for your answer"));
}

/// 起こせないときも、起こし直すときも、書いたものと話は残る。
#[test]
fn a_new_conversation_loses_nothing_that_was_not_sent() {
    let mut h = trusting();
    h.command(TOGGLE).type_text("early").keys("Enter");
    h.command("agent-new-conversation");
    assert_eq!((started(&h).len(), message(&h).as_str()), (2, "early"));

    let mut h = ready();
    hear(&mut h, vec![says("old")]);
    h.execute("set-agent", &["Nobody"]).command("agent-new-conversation");
    assert!(h.message().contains("No agent is called Nobody"));
    assert_eq!((started(&h).len(), talk(&h).as_str()), (1, "old"));
}

/// 描き直す前に押しても、押したものだけが戻る。
#[test]
fn the_message_that_was_pressed_is_taken_back() {
    let mut h = ready();
    for text in ["go", "aaa", "bbb"] {
        h.type_text(text).keys("Enter");
    }
    let at = talk(&h).find("[take back]").expect("a button");
    let window = Some(panes(&h)[0].id);
    h.hold = true;
    hear(&mut h, vec![finished()]);
    let _ = h.send(Input::Press { window, action: Action::Follow(at) });
    assert_eq!((h.message(), message(&h).as_str()), ("Already sent", ""));
    h.reply();
    let at = talk(&h).find("[take back]").expect("a button");
    let _ = h.send(Input::Press { window, action: Action::Follow(at) });
    assert_eq!(message(&h), "bbb");
    hear(&mut h, vec![finished()]);
    assert_eq!(told(&h), ["go", "aaa"].map(|text| Wish::Say(text.into())));
}

/// やめるよう頼んだ後の答えは、誰も待っていない。
#[test]
fn stopping_takes_the_questions_away() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    hear(&mut h, vec![asks(1)]);
    h.command("agent-stop");
    assert!(!talk(&h).contains("Allow this?"), "{}", talk(&h));
}
