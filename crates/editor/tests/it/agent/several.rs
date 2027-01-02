//! 2 つ以上の会話。届いたものは、頼んだ会話にだけ入る。

use agent::{Choice, Event, Knob, Later, Opening, Order as Wish, Role};
use editor::{Bottom, Effect, Order, Reply, Request, Task};
use testkit::{Harness, root};

use super::{TOGGLE, asks, finished, message, panes, ready, said, says, started, talk, told, trusting};

pub const NEW: &str = "agent-new-conversation";
pub const SWITCH: &str = "agent-switch-conversation";
pub const CLOSE: &str = "agent-close-conversation";
pub const PAUSED: &str = "Paused an idle conversation to make room: anything it was running has stopped";

/// `n` 番目に起こした相手から届く。
pub fn hear(h: &mut Harness, n: usize, events: Vec<Event>) {
    let request = started(h)[n].0;
    h.answer_to(request, Reply::Agent(events), false);
}

pub fn opened(id: &str, reopens: bool) -> Event {
    opened_as(id, if reopens { Later::Listed } else { Later::Never })
}

pub fn opened_as(id: &str, later: Later) -> Event {
    Event::Opened { id: id.into(), remembers: false, holds: None, later }
}

pub fn mode(value: &str) -> Vec<Knob> {
    let choices = ["plan", "code"].map(|id| Choice { id: id.into(), name: id.into(), about: String::new() });
    vec![Knob {
        id: "mode".into(),
        name: "Mode".into(),
        role: Role::Mode,
        value: value.into(),
        choices: choices.into(),
    }]
}

/// 今の会話で依頼を送る。相手は `n` 番目に起こしたもの。
pub fn work(h: &mut Harness, n: usize, reopens: bool) {
    hear(h, n, vec![opened(&format!("s{n}"), reopens), Event::Ready]);
    h.type_text(&format!("task{n}")).keys("Enter");
}

/// 後で続きから開ける会話が、`count` 個とも働いている所。
pub fn working(count: usize) -> Harness {
    let mut h = trusting();
    h.command(TOGGLE);
    for n in 0..count {
        if n > 0 {
            h.command(NEW);
        }
        work(&mut h, n, true);
    }
    h
}

pub fn title(h: &Harness) -> String {
    // ほかのサイドバーが出ていることもある
    panes(h).iter().rev().nth(1).expect("the talk").mode_line.name.trim().to_owned()
}

pub fn label(h: &Harness) -> Option<String> {
    h.editor.prompt().map(|(label, _)| label.to_owned())
}

/// 開いている会話の一覧。
pub fn listed(h: &mut Harness) -> Vec<String> {
    h.command(SWITCH);
    let Bottom::Prompt { popup, .. } = h.frame().bottom else { panic!("no list: {}", h.message()) };
    h.keys("C-g");
    popup.items.iter().map(|item| item.trim().to_owned()).collect()
}

pub fn switch(h: &mut Harness, name: &str) {
    h.command(SWITCH).type_text(name).keys("Enter");
}

pub fn is_cancelled(h: &Harness, request: Request) -> bool {
    h.effects.iter().any(|e| matches!(e, Effect::Cancel(gone) if *gone == request))
}

pub fn openings(h: &Harness) -> Vec<Opening> {
    let opening = |e: &Effect| match e {
        Effect::Start(_, Task::Agent { opening, .. }) => Some(opening.clone()),
        _ => None,
    };
    h.effects.iter().filter_map(opening).collect()
}

/// 誰に、何を伝えたか。
pub fn told_to(h: &Harness) -> Vec<(usize, Wish)> {
    let all: Vec<_> = started(h).into_iter().map(|(request, ..)| request).collect();
    let wish = |e: &Effect| match e {
        Effect::Tell(to, Order::Agent(wish)) => Some((all.iter().position(|r| r == to)?, wish.clone())),
        _ => None,
    };
    h.effects.iter().filter_map(wish).collect()
}

/// 企画の 4.5 の表。今の会話がどうあるかで、残すか、入れ替えるか。
#[test]
fn what_becomes_of_the_conversation_now_shown() {
    // 何も話していない: 使い回し、相手も起こし直さない
    let mut h = ready();
    h.type_text("draft").command(NEW);
    assert_eq!((started(&h).len(), title(&h).as_str(), message(&h).as_str()), (1, "Claude", "draft"));
    assert!(!is_cancelled(&h, started(&h)[0].0));
    // 相手が替わるなら、起こし直す
    h.execute("set-agent", &["Codex"]).command(NEW);
    assert_eq!((started(&h).len(), title(&h).as_str()), (2, "Codex"));
    assert!(is_cancelled(&h, started(&h)[0].0));

    // 働いている: 残す
    let mut h = working(1);
    h.type_text("draft").command(NEW);
    assert_eq!(h.message(), "Claude keeps working: C-c C-b goes back to it");
    assert_eq!((title(&h).as_str(), message(&h).as_str()), ("Claude  2/2", "draft"));
    assert!(!is_cancelled(&h, started(&h)[0].0));
    switch(&mut h, "working");
    assert_eq!((title(&h).as_str(), message(&h).as_str()), ("Claude  1/2", ""), "書きかけは 1 つだけ");

    // 問いがある: 残す
    let mut h = working(1);
    hear(&mut h, 0, vec![asks(1)]);
    h.command(NEW);
    assert_eq!(h.message(), "Claude keeps working: C-c C-b goes back to it");

    // 手が空いていて、後で開ける: 入れ替える
    let mut h = working(1);
    hear(&mut h, 0, vec![finished()]);
    h.command(NEW);
    assert_eq!((title(&h).as_str(), openings(&h).last()), ("Claude", Some(&Opening::default())));
    assert!(is_cancelled(&h, started(&h)[0].0) && !said(&h).contains("task0"));

    // 手が空いていて、後で開けない: 残す
    let mut h = trusting();
    h.command(TOGGLE);
    work(&mut h, 0, false);
    hear(&mut h, 0, vec![finished()]);
    h.command(NEW);
    assert_eq!(h.message(), "Kept the previous conversation: Claude cannot reopen it later");
    assert_eq!(title(&h), "Claude  2/2");
}

/// 起こせなかった会話には、残すものが無い。
#[test]
fn a_conversation_that_never_began_is_not_kept() {
    let mut h = trusting();
    h.command(TOGGLE);
    super::end(&mut h, Err("no such program".into()));
    h.command(NEW);
    assert_eq!((started(&h).len(), title(&h).as_str()), (2, "Claude"));
}

/// 替えた直後に届いた、前の会話の返事と紙。
#[test]
fn what_comes_late_goes_to_the_conversation_it_belongs_to() {
    let mut h = working(1);
    h.hold = true;
    hear(&mut h, 0, vec![says("from the first")]);
    h.command(NEW);
    h.reply();
    assert!(!talk(&h).contains("first") && !talk(&h).contains("task0"), "{}", talk(&h));
    hear(&mut h, 0, vec![says(" more"), Event::Titled("Alpha".into())]);
    hear(&mut h, 1, vec![Event::Ready, says("from the second")]);
    assert_eq!((said(&h).as_str(), title(&h).as_str()), ("from the second", "Claude  2/2"));
    switch(&mut h, "Alpha");
    assert!(said(&h).contains("from the first more"), "{}", said(&h));
    assert_eq!(title(&h), "Claude  1/2  Alpha");
}

/// 問いの番号は、会話の間で重なる。答えは、見えているものにだけ届く。
#[test]
fn an_answer_reaches_only_the_conversation_that_is_seen() {
    let mut h = working(2);
    hear(&mut h, 0, vec![asks(1)]);
    h.command("agent-allow");
    assert!(told_to(&h).iter().all(|(_, wish)| !matches!(wish, Wish::Answer { .. })), "{}", h.message());
    hear(&mut h, 1, vec![asks(1)]);
    h.command("agent-allow");
    let answered: Vec<_> =
        told_to(&h).into_iter().filter(|(_, wish)| matches!(wish, Wish::Answer { .. })).collect();
    assert_eq!(answered.iter().map(|(to, _)| *to).collect::<Vec<_>>(), [1]);
    switch(&mut h, "asks");
    h.command("agent-allow");
    assert_eq!(told_to(&h).last().map(|(to, _)| *to), Some(0));
}

/// 見せていない会話も、待たせた依頼を送る。
#[test]
fn a_waiting_message_is_sent_while_another_is_shown() {
    let mut h = working(1);
    h.type_text("next").keys("Enter").command(NEW);
    hear(&mut h, 0, vec![finished()]);
    assert_eq!(told_to(&h).last(), Some(&(0, Wish::Say("next".into()))));
    assert_eq!(message(&h), "");
}

/// 隠れた会話に戻ってきた依頼は、その会話の書く所に入る。書きかけも履歴も、会話ごと。
#[test]
fn messages_are_kept_apart() {
    let mut h = working(1);
    h.type_text("next").keys("Enter").command(NEW).type_text("second");
    let request = started(&h)[0].0;
    h.answer_to(request, Reply::Ended(Err("crashed".into())), true);
    assert_eq!(message(&h), "second");
    h.keys("M-p");
    assert_eq!(h.message(), "No earlier line");
    switch(&mut h, "failed");
    assert_eq!(message(&h), "next");
    h.keys("M-p M-p");
    assert_eq!(message(&h), "task0");
}

pub const SHARED: &str = "Another conversation is open in this folder";

/// 同じフォルダか、親子のフォルダ。
#[test]
fn a_shared_folder_is_told_while_it_is_shared() {
    let mut h = working(1);
    assert!(!talk(&h).contains(SHARED));
    h.command(NEW);
    assert_eq!(talk(&h).matches(SHARED).count(), 1, "{}", talk(&h));
    assert_eq!(said(&h), "Starting…", "断りは、話したことにならない");
    switch(&mut h, "working");
    assert!(talk(&h).contains(SHARED), "先にあった会話にも");
    h.command(CLOSE).keys("y");
    assert!(!talk(&h).contains(SHARED), "1 つになれば、消える");
}

/// 親子のフォルダも、同じファイルに書ける。隣なら、断らない。動いていない会話とも、ぶつからない。
#[test]
fn only_folders_that_overlap_are_told() {
    for (other, overlaps) in [("app", true), ("app/inner", true), ("lib", false)] {
        for is_running in [true, false] {
            let mut h = super::folder::workspace(&["app", "app/inner", "lib"]);
            h.open("app/a.rs", "|");
            h.command(TOGGLE).keys("y");
            work(&mut h, 0, false);
            if is_running {
                hear(&mut h, 0, vec![finished()]);
            } else {
                h.answer_to(started(&h)[0].0, Reply::Ended(Ok(())), true);
            }
            h.keys("C-x o");
            h.open(&format!("{other}/b.rs"), "|");
            h.command(NEW).keys("y");
            assert_eq!(title(&h), "Claude  2/2", "{}", h.message());
            assert_eq!(talk(&h).contains(SHARED), overlaps && is_running, "{other} {is_running}");
        }
    }
}

/// 会話を替えたら、前の会話についての問いは続けない。
#[test]
fn a_question_about_another_conversation_is_over() {
    let mut h = working(2);
    hear(&mut h, 1, vec![Event::Knobs(mode("plan"))]);
    hear(&mut h, 0, vec![asks(1)]);
    h.command("agent-set-option");
    assert!(label(&h).is_some());
    let _ = h.execute("agent-show-notice", &[]);
    assert_eq!((label(&h), title(&h).as_str()), (None, "Claude  1/2"));
}

/// 替えても、幅、留めてあること、選んでいるペイン、読んでいた所は変わらない。
#[test]
fn switching_keeps_the_sidebar_as_it_is() {
    let mut h = working(2);
    h.type_text("abc").keys("C-b").command("panel-toggle-pin");
    let before: Vec<_> = panes(&h).iter().map(|w| (w.id, w.rect, w.is_active)).collect();
    switch(&mut h, "working");
    assert_eq!(panes(&h).iter().map(|w| (w.id, w.rect, w.is_active)).collect::<Vec<_>>(), before);
    h.type_text("one");
    switch(&mut h, "working");
    h.type_text("X");
    assert_eq!(message(&h), "abXc");
    h.keys("C-x o");
    assert_eq!(panes(&h).len(), 2, "留めたまま");
    // 隠している間に替えても、次に出したときは、今の会話
    h.command(TOGGLE).command(TOGGLE);
    hear(&mut h, 0, vec![asks(1)]);
    h.command("agent-show-notice");
    assert_eq!((title(&h).as_str(), message(&h).as_str()), ("Claude  1/2", "one"));
}

#[test]
fn nothing_to_switch_or_close() {
    let mut h = trusting();
    for (command, why) in [(SWITCH, "No other conversation is open"), (CLOSE, "No conversation yet")] {
        h.command(command);
        assert_eq!(h.message(), why);
    }
    h.command(TOGGLE).command(SWITCH);
    assert_eq!(h.message(), "No other conversation is open");
}

/// 一覧は、前に使ったものが先で、今のものは最後。
#[test]
fn the_open_conversations_are_listed_with_their_state() {
    let mut h = working(3);
    hear(&mut h, 0, vec![Event::Titled("Alpha".into()), asks(1)]);
    hear(&mut h, 1, vec![Event::Titled("Beta\u{202e}".into()), finished()]);
    hear(&mut h, 2, vec![Event::Titled("Gamma".into()), finished()]);
    let all = listed(&mut h);
    let words: Vec<_> = all.iter().map(|line| line.split("  ").next().unwrap_or_default()).collect();
    assert_eq!(words, ["done", "asks", "idle"], "{all:?}");
    assert!(all[0].contains("Beta<202E>") || !all[0].contains('\u{202e}'), "{all:?}");
    assert!(all.iter().all(|line| line.contains("Claude")), "{all:?}");
}

/// 印は、見えていない会話の、急ぐもの 1 つ。押すと、その会話が出る。
#[test]
fn the_mark_is_of_the_most_urgent_conversation() {
    let mut h = working(3);
    hear(&mut h, 0, vec![Event::Titled("Alpha".into()), finished()]);
    hear(&mut h, 1, vec![Event::Titled("Beta".into()), asks(1)]);
    let mark = |h: &Harness| {
        let all = h.frame().windows.into_iter().filter(|w| !w.is_panel);
        let mut all = all.flat_map(|w| w.mode_line.segments().concat());
        all.find(|s| s.text.starts_with("[Claude")).map(|s| s.text)
    };
    assert_eq!(mark(&h).as_deref(), Some("[Claude asks]"), "サイドバーが出ていても、見えていない会話の分");
    h.command("agent-show-notice");
    assert_eq!((title(&h).as_str(), mark(&h).as_deref()), ("Claude  2/3  Beta", Some("[Claude done]")));
    h.command("agent-show-notice");
    assert_eq!((title(&h).as_str(), mark(&h).as_deref()), ("Claude  1/3  Alpha", Some("[Claude asks]")));
}

#[test]
fn exiting_counts_every_working_conversation() {
    let mut h = working(3);
    hear(&mut h, 0, vec![finished()]);
    h.command("save-buffers-kill-emacs");
    assert_eq!(
        label(&h).as_deref(),
        Some("2 conversations are still working: stop them and exit? (y or n) ")
    );
}

/// 休んでいる会話は、話していた相手と続ける。その間に選んだエージェントは、新しい会話のもの。
#[test]
fn a_conversation_goes_on_with_its_own_agent() {
    let mut h = working(1);
    h.execute("set-agent", &["Codex"]).command(NEW);
    hear(&mut h, 1, vec![Event::Ready]);
    let request = started(&h)[0].0;
    h.answer_to(request, Reply::Ended(Ok(())), true);
    switch(&mut h, "exited");
    h.type_text("on").keys("Enter");
    assert_eq!(
        openings(&h).last(),
        Some(&Opening::Again { id: "s0".into(), replays: false, knobs: Vec::new() })
    );
    assert!(title(&h).starts_with("Claude"), "{}", title(&h));
}

/// 過去の一覧から、もう開いている会話を選んだら、それを出す。働いているものは残す。
#[test]
fn a_past_conversation_that_is_open_is_shown() {
    let mut h = working(2);
    let past = |id: &str| agent::Past { id: id.into(), dir: root(), title: id.into(), updated: None };
    let choose = |h: &mut Harness, name: &str| {
        h.command("agent-resume-conversation");
        let request = h.effects.iter().rev().find_map(|e| match e {
            Effect::Start(request, Task::AgentPast { .. }) => Some(*request),
            _ => None,
        });
        let found = Event::Past { found: vec![past("s0"), past("other")], is_cut: false };
        h.answer_to(request.expect("a listing"), Reply::Agent(vec![found]), false);
        h.type_text(name).keys("Enter");
    };
    choose(&mut h, "s0");
    assert_eq!((started(&h).len(), title(&h).as_str()), (2, "Claude  1/2"));
    choose(&mut h, "other");
    assert_eq!(label(&h), None, "止めるかは、もう尋ねない");
    assert_eq!(title(&h), "Claude  3/3  other");
    assert!(matches!(openings(&h).last(), Some(Opening::Again { id, replays: true, .. }) if id == "other"));
    assert_eq!(told(&h).len(), 2);
}

/// 選んでいるペインの題。本文なら、ファイルの名前。
pub fn focused(h: &Harness) -> String {
    let all = h.frame().windows;
    all.iter().find(|w| w.is_active).expect("a pane").mode_line.name.trim().to_owned()
}

/// 依頼を書く所から呼んだら、どう終わっても、そこにいる。次に打つ文字が、本文のファイルに入らない。
#[test]
fn the_message_keeps_the_focus() {
    for (command, keys) in [
        (CLOSE, "y"),
        (CLOSE, "n"),
        (CLOSE, "C-g"),
        (SWITCH, "Enter"),
        (SWITCH, "C-g"),
        (NEW, ""),
        ("agent-resume-conversation", "C-g"),
    ] {
        let mut h = working(2);
        let (file, before) = (h.editor.buffers().next().expect("a file").0, focused(&h));
        let text =
            |h: &Harness| h.editor.buffers().find(|(id, _)| *id == file).map(|(_, b)| b.text().to_string());
        let old = text(&h);
        h.command(command);
        if !keys.is_empty() {
            h.keys(keys);
        }
        h.type_text("typed");
        assert_eq!((focused(&h), text(&h)), (before, old), "{command} {keys}");
        assert!(message(&h).ends_with("typed"), "{command} {keys}: {}", message(&h));
    }
}

/// 起こしている間に送った依頼は、送ったつもりのもの。
#[test]
fn a_message_that_waits_for_the_start_keeps_its_conversation() {
    let mut h = trusting();
    h.command(TOGGLE).type_text("fix it").keys("Enter").command(NEW);
    assert_eq!(h.message(), "Claude keeps working: C-c C-b goes back to it");
    assert!(!is_cancelled(&h, started(&h)[0].0) && message(&h).is_empty());
    hear(&mut h, 0, vec![opened("s0", true), Event::Ready]);
    assert_eq!(told_to(&h), [(0, Wish::Say("fix it".into()))]);
}

/// 過去の会話の一覧から選ぶ。
pub fn resume(h: &mut Harness, ids: &[&str], name: &str) {
    h.command("agent-resume-conversation");
    let request = h.effects.iter().rev().find_map(|e| match e {
        Effect::Start(request, Task::AgentPast { .. }) => Some(*request),
        _ => None,
    });
    let past = |id: &&str| agent::Past { id: (*id).into(), dir: root(), title: (*id).into(), updated: None };
    let found = Event::Past { found: ids.iter().map(past).collect(), is_cut: false };
    h.answer_to(request.expect("a listing"), Reply::Agent(vec![found]), false);
    h.type_text(name).keys("Enter");
}

/// 前の話が届く前でも、過去の会話は、新しい会話ではない。
#[test]
fn a_past_conversation_that_is_read_in_is_not_a_new_one() {
    let mut h = ready();
    resume(&mut h, &["old"], "old");
    assert!(title(&h).contains("old"));
    h.command(NEW);
    assert_eq!((title(&h).as_str(), openings(&h).last()), ("Claude", Some(&Opening::default())));
    assert!(is_cancelled(&h, started(&h)[1].0));
}

/// 読み込みの途中で落ちた会話を、また一覧から選ぶ。2 つにせず、初めから読み直す。
#[test]
fn a_past_conversation_that_broke_off_is_read_again_in_its_place() {
    let mut h = ready();
    resume(&mut h, &["old"], "old");
    h.type_text("next").keys("Enter");
    hear(&mut h, 1, vec![says("half of it")]);
    h.command(NEW);
    assert_eq!(title(&h), "Claude  2/2");
    h.answer_to(started(&h)[1].0, Reply::Ended(Err("crashed".into())), true);
    resume(&mut h, &["old"], "old");
    assert_eq!((title(&h).as_str(), message(&h).as_str()), ("Claude  1/2  old", "next"));
    assert!(matches!(openings(&h).last(), Some(Opening::Again { id, replays: true, .. }) if id == "old"));
    assert!(!said(&h).contains("half of it"), "{}", said(&h));
}

/// モードを戻せなかった会話が裏にあっても、待たせた依頼は、その会話の書く所に戻る。
#[test]
fn a_message_held_back_returns_to_its_own_conversation() {
    let mut h = ready();
    resume(&mut h, &["old"], "old");
    h.type_text("next").keys("Enter").command(NEW).type_text("other");
    let held = Event::Opened {
        id: "old".into(),
        remembers: true,
        holds: Some("The mode could not be restored".into()),
        later: Later::Listed,
    };
    hear(&mut h, 1, vec![held, Event::Ready]);
    assert_eq!(message(&h), "other");
    assert!(told_to(&h).is_empty());
    switch(&mut h, "old");
    assert_eq!(message(&h), "next");
}

/// 裏の会話でも、起こすのに時間が掛かっていることと、今できることが分かる。
#[test]
fn a_hidden_conversation_is_kept_up_to_date() {
    let mut h = trusting();
    h.command(TOGGLE).type_text("first").keys("Enter").command(NEW);
    h.elapse();
    switch(&mut h, "working");
    assert!(talk(&h).contains("download"), "{}", talk(&h));
    let buttons = |h: &Harness| panes(h).last().expect("the message").mode_line.segments().concat();
    let has = |h: &Harness, name: &str| buttons(h).iter().any(|s| s.text.contains(name));
    assert!(has(&h, "stop"), "{:?}", buttons(&h));
    hear(&mut h, 0, vec![opened("s0", true), Event::Ready]);
    h.command(NEW);
    hear(&mut h, 0, vec![Event::Titled("Alpha".into()), finished()]);
    switch(&mut h, "Alpha");
    assert!(has(&h, "send") && !has(&h, "stop"), "{:?}", buttons(&h));
}

/// 今の会話には問いが無くても、ほかにあれば、そう言う。
#[test]
fn a_question_in_another_conversation_is_pointed_at() {
    let mut h = working(2);
    h.command("agent-allow");
    assert_eq!(h.message(), "Nothing is asked");
    hear(&mut h, 0, vec![asks(1)]);
    h.command("agent-allow");
    assert_eq!(h.message(), "Another conversation is asking: C-c C-b goes to it");
}

/// 裏の会話の書きかけに足したファイルの、名前が変わった。
#[test]
fn a_file_named_in_a_hidden_conversation_is_followed() {
    let mut h = super::folder::workspace(&["app", "lib"]);
    h.open("app/a.rs", "|x");
    h.command(TOGGLE).keys("y");
    work(&mut h, 0, true);
    h.command(NEW);
    hear(&mut h, 1, vec![Event::Ready]);
    h.command("agent-add-context");
    switch(&mut h, "working");
    h.keys("C-x o").execute("rename-visited-file", &[&root().join("app").join("c.rs").to_string_lossy()]);
    h.open("lib/b.rs", "|");
    switch(&mut h, "(no title)");
    h.command(CLOSE);
    assert_eq!(message(&h), "c.rs\n");
}

/// どの会話にも同じ番号を付ける相手。続けると、どちらの話か分からなくなる。
#[test]
fn an_agent_that_mixes_up_conversations_is_ended() {
    let mut h = working(1);
    h.command(NEW).type_text("other").keys("Enter");
    hear(&mut h, 1, vec![opened("s0", true), Event::Ready]);
    assert!(is_cancelled(&h, started(&h)[1].0) && !is_cancelled(&h, started(&h)[0].0));
    assert!(said(&h).contains("it took this for another conversation"), "{}", said(&h));
    assert_eq!((message(&h).as_str(), told_to(&h).len()), ("other", 1));
}

/// 題の無い会話は、初めの依頼で見分ける。
#[test]
fn a_conversation_without_a_title_is_called_by_its_first_message() {
    let mut h = working(1);
    h.type_text("more").keys("Enter").command(NEW);
    let all = listed(&mut h);
    assert!(all[0].contains("  task0") && all[1].contains("(no title)"), "{all:?}");
    switch(&mut h, "task0");
    h.command(CLOSE).keys("y");
    assert_eq!(h.message(), "Closed task0");
}

/// 話せる間に選び直したエージェントは、次の会話のもの。相手が終わった後でも、この会話を渡さない。
#[test]
fn an_agent_chosen_while_another_runs_is_for_the_next_conversation() {
    let mut h = working(1);
    hear(&mut h, 0, vec![finished()]);
    h.execute("agent-select", &["Codex"]);
    assert!(h.message().starts_with("The next conversation will be with Codex"));
    h.answer_to(started(&h)[0].0, Reply::Ended(Err("crashed".into())), true);
    h.type_text("go on").keys("Enter");
    assert!(title(&h).starts_with("Claude"), "{}", title(&h));
    assert!(matches!(openings(&h).last(), Some(Opening::Again { id, .. }) if id == "s0"));
    // 終わった後に選び直したなら、この会話のため
    h.answer_to(started(&h)[1].0, Reply::Ended(Err("crashed".into())), true);
    h.execute("agent-select", &["Gemini"]);
    h.type_text("go on").keys("Enter");
    assert!(title(&h).starts_with("Gemini"), "{}", title(&h));
}

/// 大文字と小文字だけが違うフォルダから選んでも、同じ会話。2 つ開くと、同じ記録に 2 つが書く。
#[test]
fn a_folder_spelled_otherwise_holds_the_same_conversation() {
    for shows_another in [false, true] {
        let folders = ["app", "APP", "lib"].map(|name| root().join(name));
        let mut settings = settings::Settings::default();
        let setting = settings::Setting::find("agentTrustedFolders").expect("a setting");
        setting.set(&mut settings, &serde_json::json!(folders)).expect("a value");
        let mut h = Harness::with_environment(settings, |env| env.ignore_path_case = true);
        h.inner_tree = Some(root().join("app"));
        h.open("app/a.rs", "|x");
        h.command(TOGGLE);
        work(&mut h, 0, true);
        h.keys("C-x o");
        for name in ["APP", "lib"] {
            h.execute("add-folder-to-workspace", &[&root().join(name).to_string_lossy()]);
        }
        if shows_another {
            h.open("lib/b.rs", "|x");
            h.command(NEW);
            work(&mut h, 1, true);
            h.keys("C-x o");
            h.open("app/a.rs", "|x");
        }
        let count = started(&h).len();
        h.command("agent-resume-conversation");
        let request = h.effects.iter().rev().find_map(|e| match e {
            Effect::Start(request, Task::AgentPast { .. }) => Some(*request),
            _ => None,
        });
        let past =
            agent::Past { id: "s0".into(), dir: root().join("app"), title: "one".into(), updated: None };
        let found = Event::Past { found: vec![past], is_cut: false };
        h.answer_to(request.expect("a listing"), Reply::Agent(vec![found]), false);
        h.keys("Enter");
        assert_eq!(started(&h).len(), count, "{shows_another}: もう開いているものを見せる");
        assert!(said(&h).contains("task0"), "{shows_another}: {}", said(&h));
    }
}
