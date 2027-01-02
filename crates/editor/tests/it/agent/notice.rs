//! 隠している間に気付けることと、終えるときに尋ねること。

use agent::{Choice, Event, Order as Wish, Rest};
use editor::{Action, Effect, Input, Segment, WindowFrame};
use settings::Settings;
use testkit::{Harness, root};

use super::{
    TOGGLE, asks, end, finished, hear, message, panes, press, ready, says, started, talk, told, trusting,
};

fn texts(h: &Harness) -> Vec<WindowFrame> {
    h.frame().windows.into_iter().filter(|w| !w.is_panel).collect()
}

/// モードラインの印。
fn marks(h: &Harness) -> Vec<Segment> {
    let all = texts(h).into_iter().flat_map(|w| w.mode_line.segments().concat());
    all.filter(|s| s.text.starts_with("[Claude")).collect()
}

fn mark(h: &Harness) -> Option<String> {
    marks(h).first().map(|s| s.text.clone())
}

fn notified(h: &Harness) -> Vec<(String, &'static str)> {
    let told = |e: &Effect| match e {
        Effect::Notify { who, what } => Some((who.clone(), *what)),
        _ => None,
    };
    h.effects.iter().filter_map(told).collect()
}

fn cut_short() -> Event {
    Event::Rested(Rest::CutShort("SECRET reason".into()))
}

fn sign_in() -> Event {
    Event::SignIn {
        methods: vec![Choice { id: "web".into(), name: "Log in".into(), about: String::new() }],
        reason: String::new(),
    }
}

/// 依頼を送り、隠す。
fn hidden() -> Harness {
    let mut h = ready();
    h.type_text("SECRET task").keys("Enter").command(TOGGLE);
    h
}

#[test]
fn the_mark_tells_what_the_hidden_conversation_is_doing() {
    type Case = (&'static str, Option<&'static str>, bool, fn(&mut Harness));
    let cases: &[Case] = &[
        ("働いている", Some("[Claude working]"), false, |_| {}),
        ("問い", Some("[Claude asks]"), true, |h| hear(h, vec![asks(1)])),
        ("サインイン", Some("[Claude asks]"), true, |h| hear(h, vec![sign_in()])),
        ("終わった", Some("[Claude done]"), false, |h| hear(h, vec![finished()])),
        ("誤り", Some("[Claude failed]"), true, |h| hear(h, vec![cut_short()])),
        ("プロセスの終わり", Some("[Claude exited]"), true, |h| end(h, Ok(()))),
        ("落ちた", Some("[Claude failed]"), true, |h| end(h, Err("crashed".into()))),
        ("答えた", Some("[Claude working]"), false, |h| hear(h, vec![asks(1), Event::Withdrawn(1)])),
        ("自分でやめた", None, false, |h| {
            h.command("agent-stop");
            assert_eq!(mark(h).as_deref(), Some("[Claude working]"), "やめている途中");
            hear(h, vec![Event::Rested(Rest::Stopped)]);
        }),
        ("自分で終わらせた", None, false, |h| _ = h.command("agent-stop").command("agent-stop")),
        ("誤りの後に問い", Some("[Claude asks]"), true, |h| hear(h, vec![cut_short(), asks(1)])),
        ("問いの後に終わった", Some("[Claude exited]"), true, |h| {
            hear(h, vec![asks(1)]);
            end(h, Ok(()));
        }),
    ];
    for (name, expected, is_vital, happen) in cases {
        let mut h = hidden();
        happen(&mut h);
        assert_eq!(mark(&h).as_deref(), *expected, "{name}");
        assert_eq!(marks(&h).iter().any(|s| s.rank == 0), *is_vital, "{name}: 狭くても残す");
        // 見れば、終わり方は消える。見えている間は出さない
        h.command(TOGGLE);
        assert_eq!(mark(&h), None, "{name}: 見えている");
        h.command(TOGGLE);
        let stays = expected.filter(|e| e.ends_with("asks]") || e.ends_with("working]"));
        assert_eq!(mark(&h).as_deref(), stays, "{name}: 見た後");
    }
}

#[test]
fn nothing_is_marked_before_it_is_started_or_when_it_is_idle() {
    let mut h = trusting();
    assert_eq!(mark(&h), None);
    h.command(TOGGLE).command(TOGGLE);
    assert_eq!(mark(&h).as_deref(), Some("[Claude working]"), "起こしている途中");
    hear(&mut h, vec![Event::Ready]);
    assert_eq!(mark(&h), None);
}

/// 待たせた依頼が残っている間は、終わったと言わない。
#[test]
fn it_is_not_done_while_messages_wait() {
    let mut h = ready();
    h.type_text("a").keys("Enter").type_text("b").keys("Enter").command(TOGGLE);
    hear(&mut h, vec![finished()]);
    assert_eq!((mark(&h).as_deref(), notified(&h).len()), (Some("[Claude working]"), 0));
    assert!(!h.message().contains("finished"), "{}", h.message());
    hear(&mut h, vec![finished()]);
    assert_eq!((mark(&h).as_deref(), notified(&h).len()), (Some("[Claude done]"), 1));
}

/// 見ていない誤りは、後の依頼が終わっても残る。終わりは、どれも 1 度ずつ知らせる。
#[test]
fn a_failure_stays_until_it_is_seen() {
    const FAILED: &str = "has stopped with an error";
    for (second, expected) in [
        (finished(), vec![FAILED, "has finished"]),
        (cut_short(), vec![FAILED, FAILED]),
        (Event::Rested(Rest::Stopped), vec![FAILED]),
    ] {
        let mut h = ready();
        h.type_text("a").keys("Enter").type_text("b").keys("Enter").command(TOGGLE);
        hear(&mut h, vec![cut_short()]);
        assert_eq!(mark(&h).as_deref(), Some("[Claude failed]"));
        hear(&mut h, vec![second]);
        assert_eq!(mark(&h).as_deref(), Some("[Claude failed]"));
        assert_eq!(notified(&h).iter().map(|n| n.1).collect::<Vec<_>>(), expected);
    }
}

/// 保存できずに送らなかったことも、隠していれば印で分かる。
#[test]
fn a_message_that_was_not_sent_is_marked() {
    let mut h = trusting();
    h.type_text("!").command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    (h.hold, h.is_disk_full) = (true, true);
    h.type_text("go").keys("Enter y").command(TOGGLE);
    assert_eq!(mark(&h).as_deref(), Some("[Claude working]"));
    h.reply();
    assert_eq!(mark(&h).as_deref(), Some("[Claude failed]"));
    assert!(h.message().starts_with("Not saved: "), "わけを、ほかの知らせで消さない: {}", h.message());
    assert!(notified(&h).is_empty());
    h.command(TOGGLE);
    assert_eq!((mark(&h), message(&h)), (None, "go".into()));
}

#[test]
fn the_mark_is_on_one_pane_and_opens_the_conversation() {
    let mut h = hidden();
    hear(&mut h, vec![asks(1)]);
    h.command("split-window-right").command("get-tab-width");
    let marked: Vec<_> = texts(&h).into_iter().filter(|w| w.mode_line.notice.is_some()).collect();
    assert_eq!(marked.iter().map(|w| w.is_active).collect::<Vec<_>>(), [true], "最後に選んだペインだけ");
    assert_eq!(mark(&h).as_deref(), Some("[Claude asks]"), "別の知らせが出ても残る");
    // ほかのサイドバーを選んでいても、本文のペインに残る
    h.command("toggle-undo-sidebar");
    assert_eq!(marks(&h).len(), 1);
    let Some(Action::Command(name)) = marks(&h)[0].action.clone() else { panic!("not a command") };
    for _ in 0..2 {
        let window = Some(texts(&h)[0].id);
        let _ = h.send(Input::Press { window, action: Action::Command(name) });
        assert_eq!(panes(&h).iter().filter(|w| w.mode_line.name == "Message").count(), 1, "隠すことはしない");
        assert!(talk(&h).contains("Allow this?"));
    }
}

#[test]
fn showing_a_notice_without_a_conversation_is_refused() {
    let mut h = trusting();
    assert_eq!(h.command("agent-show-notice").message(), "No conversation yet");
    assert!(panes(&h).is_empty() && started(&h).is_empty());
}

#[test]
fn another_application_is_told_once() {
    type Case = (&'static str, fn(&mut Harness));
    let cases: &[Case] = &[
        ("is asking you something", |h| hear(h, vec![asks(1)])),
        ("is asking you something", |h| hear(h, vec![sign_in()])),
        ("has finished", |h| hear(h, vec![finished()])),
        ("has stopped with an error", |h| hear(h, vec![cut_short()])),
        ("has stopped with an error", |h| end(h, Err("SECRET".into()))),
        ("has ended", |h| end(h, Ok(()))),
    ];
    for (what, happen) in cases {
        for is_hidden in [true, false] {
            let mut h = hidden();
            if !is_hidden {
                h.command(TOGGLE);
            }
            happen(&mut h);
            h.command("get-tab-width");
            if started(&h).len() == 1 && *what != "has ended" {
                hear(&mut h, vec![Event::Usage { used: 1, size: 2 }]);
            }
            assert_eq!(notified(&h), [("Claude".into(), *what)], "{is_hidden}");
            let mut h = hidden();
            h.execute("set-agent-notifications", &["off"]);
            happen(&mut h);
            assert!(notified(&h).is_empty());
            assert_eq!(h.message(), format!("Claude {what}"), "エコー行には、いつも出す");
        }
    }
    // 自分でやめたことは、知らせない
    let mut h = hidden();
    h.command("agent-stop");
    hear(&mut h, vec![Event::Rested(Rest::Stopped)]);
    assert!(notified(&h).is_empty());
    // 次の依頼のことは、また知らせる
    let mut h = ready();
    for _ in 0..2 {
        h.type_text("x").keys("Enter");
        hear(&mut h, vec![finished()]);
    }
    assert_eq!(notified(&h).len(), 2);
}

/// 解けてからもう 1 度起きたら、もう 1 度知らせる。
#[test]
fn what_happens_again_is_told_again() {
    type Case = (&'static str, fn(&mut Harness), fn(&mut Harness));
    let again = |h: &mut Harness| _ = h.command(TOGGLE).command("agent-new-conversation").command(TOGGLE);
    let cases: &[Case] = &[
        ("問いに答えた", |h| hear(h, vec![asks(1)]), |h| hear(h, vec![Event::Withdrawn(1)])),
        (
            "問いの後に始め直した",
            |h| hear(h, vec![asks(1)]),
            |h| {
                h.command(TOGGLE).command("agent-new-conversation").keys("y").command(TOGGLE);
            },
        ),
        ("サインインの後に始め直した", |h| hear(h, vec![sign_in()]), again),
        ("サインインした", |h| hear(h, vec![sign_in()]), |h| hear(h, vec![Event::Ready])),
        ("誤り", |h| hear(h, vec![cut_short()]), again),
        ("プロセスの終わり", |h| end(h, Ok(())), again),
    ];
    for (name, happen, undo) in cases {
        let mut h = hidden();
        happen(&mut h);
        undo(&mut h);
        h.command("keyboard-quit");
        assert!(!h.message().starts_with("Claude "), "{name}");
        happen(&mut h);
        assert_eq!(notified(&h).len(), 2, "{name}: {}", h.message());
        assert!(h.message().starts_with("Claude "), "{name}: {}", h.message());
    }
}

/// 画面を共有していることがある。頼まなくても出るものに、仕事の中身を書かない。
#[test]
fn what_appears_by_itself_never_tells_about_the_work() {
    for event in [asks(1), cut_short(), finished(), sign_in()] {
        let mut h = hidden();
        h.open("SECRET.rs", "");
        h.command("scratch-buffer");
        hear(&mut h, vec![says("SECRET answer"), event]);
        let shown = format!("{:?} {} {:?}", mark(&h), h.message(), notified(&h));
        assert!(!shown.contains("SECRET") && !shown.contains(&*root().to_string_lossy()), "{shown}");
    }
}

fn is_asked(h: &Harness, question: &str) -> bool {
    h.editor.prompt().is_some_and(|(label, _)| label == question)
}

#[test]
fn exiting_while_it_works_asks_first() {
    const STOP: &str = "Claude is still working: stop it and exit? (y or n) ";
    for command in ["quit", "save-buffers-kill-emacs"] {
        for is_asking in [false, true] {
            let mut h = hidden();
            if is_asking {
                hear(&mut h, vec![asks(1)]);
            }
            h.command(command);
            assert!(is_asked(&h, STOP) && !h.has_quit(), "{command}: {:?}", h.editor.prompt());
            h.keys("n");
            assert!(!h.has_quit() && h.editor.prompt().is_none());
            h.command(command).keys("y");
            assert!(h.has_quit(), "{command}");
        }
        let mut h = hidden();
        hear(&mut h, vec![finished()]);
        assert!(h.command(command).has_quit(), "働いていなければ、尋ねない");
    }
    // 保存を待っている依頼
    let mut h = trusting();
    h.type_text("!").command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.hold = true;
    h.type_text("go").keys("Enter y").command("quit").keys("n");
    assert!(is_asked(&h, STOP), "{:?}", h.editor.prompt());
    // 未保存の問いが先。終えないなら、保存もしない
    let mut h = hidden();
    h.type_text("!").command("quit");
    assert!(h.editor.prompt().is_some_and(|(label, _)| label.starts_with("Save a.rs")));
    h.keys("y");
    assert!(is_asked(&h, STOP));
    h.keys("n");
    assert_eq!((h.has_quit(), h.disk("a.rs")), (false, "one\ntwo\n"));
    h.command("quit").keys("y y");
    assert_eq!((h.has_quit(), h.disk("a.rs")), (true, "one!\ntwo\n"));
}

#[test]
fn hiding_the_window_does_not_ask() {
    let settings = Settings { close_to_tray: true, agent_folders: vec![root()], ..Settings::default() };
    let mut h = Harness::with_environment(settings, |env| env.has_tray = true);
    h.open("a.rs", "|");
    h.command(TOGGLE);
    hear(&mut h, vec![Event::Ready]);
    h.type_text("go").keys("Enter").command("quit");
    assert!(h.editor.prompt().is_none() && h.effects.iter().any(|e| matches!(e, Effect::Hide)));
    h.command("save-buffers-kill-emacs");
    assert!(h.editor.prompt().is_some_and(|(label, _)| label.contains("still working")));
}

/// こちらで選べる方法の無い相手。手元の端末でサインインしてから、起こし直す。
#[test]
fn signing_in_elsewhere_is_followed_by_starting_again() {
    let mut h = trusting();
    h.command(TOGGLE).type_text("hello").keys("Enter").type_text("draft");
    hear(&mut h, vec![Event::SignIn { methods: Vec::new(), reason: String::new() }]);
    assert!(talk(&h).contains("claude auth login"), "{}", talk(&h));
    let window = Some(panes(&h)[0].id);
    let _ = h.send(Input::Press { window, action: Action::CopyCode(0) });
    assert_eq!(h.host.clipboard.as_deref(), Some("claude auth login"));
    h.command(TOGGLE);
    assert_eq!(mark(&h).as_deref(), Some("[Claude asks]"));
    h.command(TOGGLE);
    press(&mut h, "[Start again]");
    assert_eq!((started(&h).len(), started(&h)[0].1 == started(&h)[1].1), (2, true));
    assert_eq!(message(&h), "hello\n\ndraft", "待たせた依頼は、送らずに戻す");
    hear(&mut h, vec![Event::Ready]);
    assert!(told(&h).is_empty() && !talk(&h).contains("Start again"), "{}", talk(&h));
}

#[test]
fn a_sign_in_that_runs_out_halfway_can_be_done_elsewhere() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    hear(&mut h, vec![cut_short(), Event::SignIn { methods: Vec::new(), reason: String::new() }]);
    press(&mut h, "[Start again]");
    hear(&mut h, vec![Event::Ready]);
    assert_eq!(told(&h), [Wish::Say("go".into())], "途中で切れた依頼は、勝手に送り直さない");
    assert_eq!(h.command(TOGGLE).command(TOGGLE).keys("M-p").editor.prompt(), None);
    assert_eq!(message(&h), "go");
}

/// 名前が同じでも、行を替えた相手には、知っているコマンドを勧めない。
#[test]
fn an_agent_of_your_own_is_not_told_a_command() {
    let mut h = trusting();
    h.execute("set-agent-servers", &[r#"{"Claude": "my-claude"}"#]).command(TOGGLE);
    hear(&mut h, vec![Event::SignIn { methods: Vec::new(), reason: String::new() }]);
    assert!(
        talk(&h).contains("Sign in with the agent's own command, then press Start again"),
        "{}",
        talk(&h)
    );
    assert!(!talk(&h).contains("claude auth"));
}

#[test]
fn an_old_start_again_does_nothing() {
    let mut h = trusting();
    h.command(TOGGLE);
    hear(&mut h, vec![Event::SignIn { methods: Vec::new(), reason: String::new() }]);
    let at = talk(&h).find("[Start again]").expect("a button");
    h.hold = true;
    h.command("agent-stop");
    let window = Some(panes(&h)[0].id);
    let _ = h.send(Input::Press { window, action: Action::Follow(at) });
    assert_eq!(started(&h).len(), 1);
    // 信頼を取り消した後
    let mut h = trusting();
    h.command(TOGGLE);
    hear(&mut h, vec![Event::SignIn { methods: Vec::new(), reason: String::new() }]);
    h.execute("set-agent-trusted-folders", &["[]"]);
    press(&mut h, "[Start again]");
    assert_eq!((started(&h).len(), h.message()), (1, "Not allowed: the agent was not started"));
}

/// 題には、依頼の言葉が入る。頼まれなくても出るものには、書かない。
#[test]
fn a_title_is_never_told_unasked() {
    for event in [finished(), cut_short(), asks(1)] {
        let mut h = hidden();
        hear(&mut h, vec![Event::Titled("SECRET title".into()), event]);
        let shown = format!("{} {:?} {:?}", h.message(), notified(&h), mark(&h));
        assert!(shown.contains("Claude") && !shown.contains("SECRET"), "{shown}");
        assert!(marks(&h).iter().all(|mark| !mark.text.contains("SECRET")));
    }
}
