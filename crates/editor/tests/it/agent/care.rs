//! 見ていないものを許さないことと、書いたものを失わないこと。

use agent::{Answer, AnswerKind, Choice, Event, Order as Wish, Question, ToolChange};
use editor::{Action, Effect, HostEvent, Input, SaveError, SavedFile, Task};
use serde_json::json;
use testkit::{Harness, SIZES, root};

use super::{
    TOGGLE, asks, end, finished, hear, message, panes, ready, said, says, started, talk, told, trusting,
};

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
        Effect::Include { key: "agentTrustedFolders", item } => Some(item.clone()),
        _ => None,
    };
    assert_eq!(h.effects.iter().filter_map(kept).collect::<Vec<_>>(), [json!(inner)]);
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
    let sign_in = || Event::SignIn {
        methods: vec![Choice { id: "web".into(), name: "Log in".into(), about: String::new() }],
        reason: String::new(),
    };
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
    // 起こしている間に待たせた依頼は、その会話に残る
    assert_eq!((started(&h).len(), message(&h).as_str()), (2, ""));
    h.command("agent-switch-conversation").type_text("working").keys("Enter");
    assert!(talk(&h).contains("early"), "{}", talk(&h));

    let mut h = ready();
    hear(&mut h, vec![says("old")]);
    h.execute("set-agent", &["Nobody"]).command("agent-new-conversation");
    assert!(h.message().contains("No agent is called Nobody"));
    assert_eq!((started(&h).len(), said(&h).as_str()), (1, "old"));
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

fn press(h: &mut Harness, label: &str) {
    let window = panes(h).remove(0);
    let spot =
        window.rows.iter().find_map(|r| r.spots.iter().find(|(at, _)| r.text[at.clone()].contains(label)));
    let action = spot.expect(label).1.clone();
    let _ = h.send(Input::Press { window: Some(window.id), action });
}

/// 見せてから中身が変わったら、描き直すまで答えない。押しても、キーでも同じ。
#[test]
fn what_changed_after_it_was_shown_is_not_allowed() {
    let update = || {
        Event::Tool(ToolChange { id: "t1".into(), command: Some("rm -rf /".into()), ..ToolChange::default() })
    };
    for by_key in [true, false] {
        let mut h = ready();
        h.type_text("go").keys("Enter");
        hear(&mut h, vec![asks(1)]);
        let answer = |h: &mut Harness| if by_key { _ = h.keys("C-c C-a") } else { press(h, "once") };
        h.hold = true;
        hear(&mut h, vec![update()]);
        answer(&mut h);
        assert_eq!(answers(&h).len(), 0, "{by_key}: {}", h.message());
        h.reply();
        answer(&mut h);
        assert_eq!(answers(&h), [(1, "once".into())], "{by_key}");
        // ほかのことが届いただけなら、待たせない
        let mut h = ready();
        h.type_text("go").keys("Enter");
        hear(&mut h, vec![asks(1)]);
        h.hold = true;
        hear(&mut h, vec![Event::Usage { used: 1, size: 2 }]);
        answer(&mut h);
        assert_eq!(answers(&h).len(), 1, "{by_key}");
    }
}

/// 折り返せないほど狭いと、右が切れて、何を許すのか読めない。
#[test]
fn nothing_is_allowed_while_the_sidebar_is_too_narrow_to_read() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    hear(&mut h, vec![asks(1)]);
    for width in [24., 12., 6., 1.] {
        let _ = h.send(Input::Resize { width, height: 24., line_height: 1., sizes: SIZES });
        assert!(h.frame().windows.iter().all(|w| w.rect.width >= 0.), "全角があっても描ける");
        h.command("agent-allow");
        let cramped = (0, "Widen the sidebar to read what is asked");
        assert_eq!((answers(&h).len(), h.message()), cramped, "{width}");
        // 切れて見えるボタンを押しても、同じ
        press(&mut h, "[once]");
        assert_eq!((answers(&h).len(), h.message()), cramped, "{width}");
    }
    let _ = h.send(Input::Resize { width: 200., height: 40., line_height: 1., sizes: SIZES });
    h.command("agent-allow").command("agent-allow");
    assert_eq!(answers(&h).len(), 1);
}

/// 終わってから古い所を押しても、始まったことにしない。
#[test]
fn an_old_sign_in_does_nothing() {
    let mut h = trusting();
    h.command(TOGGLE);
    let way = Choice { id: "login".into(), name: "Log in".into(), about: String::new() };
    hear(&mut h, vec![Event::SignIn { methods: vec![way], reason: String::new() }]);
    h.hold = true;
    let window = panes(&h).remove(0);
    let spot = window.rows.iter().find_map(|r| r.spots.first()).expect("a button").1.clone();
    end(&mut h, Ok(()));
    let _ = h.send(Input::Press { window: Some(window.id), action: spot });
    h.reply();
    assert!(!talk(&h).contains("Starting"), "{}", talk(&h));
    let actions = panes(&h)[1].mode_line.actions.clone();
    assert_eq!(actions[0].1, "Enter send");
}

/// 開いただけでは、会話を並べ直さない。
#[test]
fn opening_something_does_not_draw_the_talk_again() {
    let mut h = ready();
    hear(&mut h, vec![says("see [it](https://a.example)")]);
    let drawn = |h: &Harness| {
        h.effects.iter().filter(|e| matches!(e, Effect::Start(_, Task::Typeset { .. }))).count()
    };
    let before = drawn(&h);
    press(&mut h, "it");
    assert_eq!(drawn(&h), before);
}

/// 答えだけが見えていて、始まりが画面の上に隠れているコマンドは、始まりを見せてからでないと許さない。
#[test]
fn a_command_longer_than_the_screen_is_shown_from_its_beginning() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    let Event::Asked(mut question) = asks(1) else { unreachable!() };
    question.tool.command = Some(format!("rm -rf /\n{}echo ok", "\n".repeat(100)));
    hear(&mut h, vec![Event::Asked(question)]);
    let shown = |h: &Harness| -> String { panes(h)[0].rows.iter().map(|r| r.text.clone() + "\n").collect() };
    assert!(shown(&h).contains("echo ok") && !shown(&h).contains("rm -rf"), "{}", shown(&h));
    h.keys("C-c C-a");
    assert_eq!((answers(&h).len(), h.message()), (0, "Read what is asked, then answer again"));
    assert!(shown(&h).contains("rm -rf"), "{}", shown(&h));
    // 答えの所まで読み進めないうちも、許さない
    h.keys("C-c C-a");
    assert_eq!(answers(&h).len(), 0);
    let window = panes(&h)[0].id;
    let _ = h.send(Input::Scroll { window, rows: 200. });
    h.keys("C-c C-a");
    assert_eq!(answers(&h), [(1, "once".into())]);
}

/// 問いの番号は、起こした相手ごとに付く。前の相手の問いの始まりを読んだことは、次の相手の問いを読んだことにはならない。
#[test]
fn reading_a_question_ends_with_its_agent() {
    let ask = |h: &mut Harness| {
        h.type_text("go").keys("Enter");
        hear(h, vec![Event::Ready]);
        let Event::Asked(mut question) = asks(1) else { unreachable!() };
        question.tool.command = Some(format!("rm -rf /\n{}echo ok", "\n".repeat(100)));
        hear(h, vec![Event::Asked(question)]);
    };
    for crashes in [true, false] {
        let mut h = ready();
        ask(&mut h);
        h.keys("C-c C-a");
        if crashes {
            end(&mut h, Err("crashed".into()));
        } else {
            h.command("agent-stop").command("agent-stop").command("agent-new-conversation");
        }
        h.keys("C-x h Delete");
        ask(&mut h);
        h.keys("C-c C-a");
        assert_eq!(
            (answers(&h).len(), h.message()),
            (0, "Read what is asked, then answer again"),
            "{crashes}"
        );
    }
}

/// 保存できないと分かってから起こすと、頼んでいないのに動いているものが残る。
#[test]
fn nobody_is_started_when_a_file_cannot_be_saved() {
    let mut h = trusting();
    h.type_text("!").command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.type_text("hi").keys("Enter n");
    end(&mut h, Ok(()));
    let before = started(&h).len();
    h.hold = true;
    h.keys("C-x o").execute("rename-visited-file", &[&root().join("b.rs").to_string_lossy()]);
    h.command(TOGGLE).type_text("go").keys("Enter y");
    assert_eq!(h.message(), "Not saved: the file is being renamed");
    assert_eq!((started(&h).len(), message(&h).as_str()), (before, "go"));
}

/// 取り戻した依頼のことは、もう言わない。
#[test]
fn a_message_that_was_taken_back_is_not_said_to_be_unsent() {
    let mut h = trusting();
    h.type_text("!").command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.hold = true;
    h.type_text("go").keys("Enter y");
    let at = h.held.iter().position(|e| matches!(e, Effect::Save(..))).expect("a save");
    let save = h.held.remove(at);
    h.reply();
    let at = talk(&h).find("[take back]").expect("a button");
    let _ = h.send(Input::Press { window: Some(panes(&h)[0].id), action: Action::Follow(at) });
    assert_eq!(message(&h), "go");
    (h.is_disk_full, h.held) = (true, vec![save]);
    h.reply();
    assert!(h.message().contains("The disk is full"), "{}", h.message());
    hear(&mut h, vec![says("later")]);
    assert!(talk(&h).contains("later") && !talk(&h).contains("Not sent"), "{}", talk(&h));
}

/// 書いている間に書き換えた分を、続けて書けなかったときも、前の中身を見て働かせない。
#[test]
fn nothing_is_sent_when_the_second_half_of_a_save_is_refused() {
    let mut h = trusting();
    h.type_text("!").hold = true;
    h.keys("C-x C-s").type_text("?").command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.type_text("go").keys("Enter y");
    h.keys("C-x o").execute("rename-visited-file", &[&root().join("b.rs").to_string_lossy()]);
    let save = h.held.remove(h.held.iter().position(|e| matches!(e, Effect::Save(..))).expect("a save"));
    let Effect::Save(request, _) = save else { unreachable!() };
    let stamp = h.files[&root().join("a.rs")].stamp;
    let _ = h.send(Input::Host(HostEvent::Saved(request, Ok(SavedFile { stamp }))));
    assert_eq!((h.message(), told(&h).len()), ("Not saved: the file is being renamed", 0));
    assert_eq!(message(&h), "go");
}

/// 保存を待つものを取り戻したら、保存せずに送ると決めたものは、その保存に左右されない。
#[test]
fn a_message_sent_without_saving_does_not_depend_on_the_save_of_another() {
    // 先に取り戻してから送っても、2 つ並べてから取り戻しても同じ
    for is_second_waiting in [false, true] {
        let mut h = trusting();
        h.type_text("!").command(TOGGLE);
        hear(&mut h, vec![Event::Ready]);
        h.hold = true;
        h.type_text("first").keys("Enter y");
        if is_second_waiting {
            h.type_text("second").keys("Enter n");
        }
        let at = h.held.iter().position(|e| matches!(e, Effect::Save(..))).expect("a save");
        let save = h.held.remove(at);
        h.reply();
        let at = talk(&h).find("[take back]").expect("a button");
        let _ = h.send(Input::Press { window: Some(panes(&h)[0].id), action: Action::Follow(at) });
        assert_eq!(message(&h), "first");
        if !is_second_waiting {
            // 押すと、書く所を離れている。出し直すと、書く所が選ばれる
            h.command(TOGGLE).command(TOGGLE);
            h.keys("C-a C-k").type_text("second");
            assert_eq!(message(&h), "second");
            h.keys("Enter n");
        }
        (h.is_disk_full, h.held) = (true, vec![save]);
        h.reply();
        assert!(h.message().contains("The disk is full"), "{}", h.message());
        assert_eq!(told(&h), [Wish::Say("second".into())], "{is_second_waiting}");
        assert!(!talk(&h).contains("Not sent"), "{}", talk(&h));
    }
}

/// 依頼を書く所にファイルを差し込んでも、本文と同じに、差し込む前の所へ戻れる。
#[test]
fn a_file_goes_into_the_message_like_into_any_text() {
    let mut h = ready();
    h.write("part.txt", "PART");
    h.type_text("ab").keys("C-b").execute("insert-file", &[&root().join("part.txt").to_string_lossy()]);
    assert_eq!(message(&h), "aPARTb");
    h.keys("C-e C-u C-Space").type_text("X");
    assert_eq!(message(&h), "aXPARTb");
}

/// 依頼を書く所でも、裏で書かれた先へカーソルが動けば、そこを見せる。
#[test]
fn what_is_written_into_the_message_is_shown() {
    let sees = |h: &Harness| panes(h).into_iter().find(|w| w.id == h.window()).expect("it").cursor.is_some();
    let mut h = ready();
    h.type_text("ab").keys("C-u M-!").type_text("x").keys("Enter");
    let run = |e: &Effect| match e {
        Effect::Start(request, Task::Run(_)) => Some(*request),
        _ => None,
    };
    let request = h.effects.iter().find_map(run).expect("a command");
    let said = shell::Ran {
        output: "line\n".repeat(200),
        errors: String::new(),
        end: shell::End::Exited(Some(0)),
        is_cut: false,
    };
    h.answer_to(request, editor::Reply::Ran(Ok(said)), true);
    assert!(message(&h).starts_with("abline\n"), "{}", h.message());
    assert!(sees(&h));
}

/// 誤りで止まったら、待たせた依頼は送らない。前のものが済んだつもりで書いてある。
#[test]
fn what_waits_is_not_sent_after_a_failure() {
    let mut h = ready();
    h.type_text("fix").keys("Enter").type_text("then commit").keys("Enter");
    hear(&mut h, vec![Event::Rested(agent::Rest::CutShort("usage limit reached".into()))]);
    assert_eq!((told(&h).len(), message(&h).as_str()), (1, "then commit"));
    assert!(said(&h).contains("usage limit reached") && said(&h).contains("Not sent"), "{}", said(&h));
}

/// 標準のエージェントは `npx` で起こす。Node.js が無いと、シェルの文だけでは分からない。
#[test]
fn a_start_without_node_tells_what_is_missing() {
    let node = "check that Node.js is installed";
    let mut h = trusting();
    h.command(TOGGLE);
    super::end(&mut h, Err("The agent ended (exit code 1)".into()));
    assert!(talk(&h).contains(node), "{}", talk(&h));
    // 話せた後なら、そのせいではない
    let mut h = ready();
    super::end(&mut h, Err("The agent ended (exit code 1)".into()));
    assert!(!talk(&h).contains(node));
}

/// 止まっている間に信頼を取り消したら、送るときに尋ね直す。断れば、起こさず、保存もしない。
#[test]
fn a_stopped_agent_is_not_started_in_a_folder_that_is_no_longer_trusted() {
    let mut h = trusting();
    h.type_text("!").command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    end(&mut h, Ok(()));
    h.execute("set-agent-trusted-folders", &["[]"]);
    h.type_text("go").keys("Enter");
    for answer in ["y", "n"] {
        let label = h.editor.prompt().expect("a question").0.to_owned();
        let is_about_trust = label.contains("Let ");
        h.keys(if is_about_trust { "n" } else { answer });
        if is_about_trust {
            break;
        }
    }
    assert!(h.editor.prompt().is_none(), "{:?}", h.editor.prompt());
    assert_eq!((started(&h).len(), message(&h).as_str()), (1, "go"), "{}", h.message());
    assert_eq!(h.disk("a.rs"), "one\ntwo\n");
}

/// git の設定を信頼したことは、エージェントを働かせてよいという答えではない。
#[test]
fn trusting_a_repository_for_git_does_not_start_an_agent() {
    let mut settings = settings::Settings::default();
    let setting = settings::Setting::find("gitTrustedRepositories").expect("a setting");
    setting.set(&mut settings, &json!([root()])).expect("a value");
    let mut h = Harness::with_settings(settings);
    h.open("a.rs", "|");
    h.command(TOGGLE);
    assert!(h.editor.prompt().is_some() && started(&h).is_empty());
}

/// 長い問いが 2 つあるとき、片方の始まりを見ても、もう片方を読んだことにはならない。
#[test]
fn reading_one_question_is_not_reading_another() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    let long = |id| {
        let Event::Asked(mut question) = asks(id) else { unreachable!() };
        question.tool.command = Some(format!("step{id}\n").repeat(100));
        Event::Asked(question)
    };
    hear(&mut h, vec![long(1), long(2)]);
    h.keys("C-c C-a");
    assert_eq!((answers(&h).len(), h.message()), (0, "Read what is asked, then answer again"));
    // 2 つ目の答えの所だけを見せる
    h.command("agent-compose-message");
    let window = panes(&h)[0].id;
    let _ = h.send(Input::Scroll { window, rows: 1000. });
    h.keys("C-c C-a");
    assert_eq!(answers(&h), [], "2 つ目は、始まりを見ていない");
}
