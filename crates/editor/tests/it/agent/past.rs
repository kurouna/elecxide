//! 過去の会話と、落ちた後の続き。

use agent::{Choice, Event, Knob, Later, Opening, Order as Wish, Past, Role, ToolChange};
use editor::{Bottom, Effect, Reply, Request, Task};
use testkit::{Harness, root};

use super::folder::workspace;
use super::{TOGGLE, asks, end, finished, hear, message, panes, ready, said, says, started, told, trusting};

const RESUME: &str = "agent-resume-conversation";

fn openings(h: &Harness) -> Vec<Opening> {
    let of = |effect: &Effect| match effect {
        Effect::Start(_, Task::Agent { opening, .. }) => Some(opening.clone()),
        _ => None,
    };
    h.effects.iter().filter_map(of).collect()
}

/// 一覧を頼んだ仕事と、そのフォルダ。
fn listing(h: &Harness) -> Vec<(Request, std::path::PathBuf)> {
    let of = |effect: &Effect| match effect {
        Effect::Start(request, Task::AgentPast { dir, .. }) => Some((*request, dir.clone())),
        _ => None,
    };
    h.effects.iter().filter_map(of).collect()
}

fn found(h: &mut Harness, events: Vec<Event>) {
    let request = listing(h).last().expect("not listing").0;
    h.answer_to(request, Reply::Agent(events), false);
}

fn listed(h: &mut Harness, how: Result<(), String>) {
    let request = listing(h).last().expect("not listing").0;
    h.answer_to(request, Reply::Ended(how), true);
}

fn past(id: &str, title: &str, updated: &str) -> Past {
    Past { id: id.into(), dir: root(), title: title.into(), updated: Some(updated.into()) }
}

fn two() -> Event {
    let found = vec![
        past("old", "Write the docs", "2026-12-30T08:00:00Z"),
        past("new", "Fix the parser", "2027-01-02T10:30:00Z"),
    ];
    Event::Past { found, is_cut: false }
}

fn is_cancelled(h: &Harness, request: Request) -> bool {
    h.effects.iter().any(|effect| matches!(effect, Effect::Cancel(gone) if *gone == request))
}

/// 一覧の届いた所。
fn choosing(h: &mut Harness) {
    h.command(RESUME);
    found(h, vec![two()]);
    listed(h, Ok(()));
}

fn candidates(h: &Harness) -> Vec<String> {
    let Bottom::Prompt { popup, .. } = h.frame().bottom else { return Vec::new() };
    popup.items.iter().map(|item| item.trim().to_owned()).collect()
}

fn notice(h: &Harness) -> Option<String> {
    let Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("no question") };
    notice
}

fn label(h: &Harness) -> String {
    h.editor.prompt().map(|(label, _)| label.to_owned()).unwrap_or_default()
}

fn opened(id: &str, remembers: bool, holds: Option<&str>) -> Event {
    Event::Opened { id: id.into(), remembers, holds: holds.map(str::to_owned), later: Later::Listed }
}

fn mode(value: &str) -> Event {
    let choice = |id: &str| Choice { id: id.into(), name: id.into(), about: String::new() };
    let choices = vec![choice("plan"), choice("code")];
    Event::Knobs(vec![Knob {
        id: "mode".into(),
        name: "Mode".into(),
        role: Role::Mode,
        value: value.into(),
        choices,
    }])
}

fn again(id: &str, replays: bool) -> Opening {
    Opening::Again { id: id.into(), replays, knobs: Vec::new() }
}

fn title(h: &Harness) -> String {
    panes(h)[0].mode_line.name.clone()
}

/// 依頼を 1 つ送り、終わった所。
fn talked() -> Harness {
    let mut h = trusting();
    h.command(TOGGLE);
    hear(&mut h, vec![mode("code"), opened("s1", false, None), Event::Ready]);
    h.type_text("first").keys("Enter");
    hear(&mut h, vec![says("Done it"), finished()]);
    h
}

#[test]
fn past_conversations_are_listed_newest_first() {
    let mut h = trusting();
    h.command(RESUME);
    assert!(started(&h).is_empty(), "一覧を見るだけでは、会話を始めない");
    assert_eq!(listing(&h)[0].1, root());
    assert_eq!(label(&h), format!("Past conversation in {}: ", root().display()));
    found(&mut h, vec![two()]);
    assert_eq!(candidates(&h), ["2027-01-02 10:30  Fix the parser", "2026-12-30 08:00  Write the docs"]);
    h.type_text("docs");
    assert_eq!(candidates(&h), ["2026-12-30 08:00  Write the docs"]);
    h.keys("C-a C-k").type_text("2027-01");
    assert_eq!(candidates(&h), ["2027-01-02 10:30  Fix the parser"]);
    // 後から届いても、選んでいるものは変わらない
    found(
        &mut h,
        vec![Event::Past { found: vec![past("c", "Newest", "2027-01-03T00:00:00Z")], is_cut: false }],
    );
    assert_eq!(candidates(&h).len(), 2);
    h.keys("Enter");
    assert_eq!(openings(&h), [again("new", true)]);
}

/// 大文字と小文字や、区切りの違いは、エージェントではなく編集器が知っている。
#[test]
fn only_those_of_the_folder_are_listed() {
    let mut h = trusting();
    h.command(RESUME);
    let other = Past { dir: root().join("other"), ..past("x", "Elsewhere", "2027-01-02T00:00:00Z") };
    let same = past("a", "Here", "2027-01-02T00:00:00Z");
    let untitled = Past { updated: None, title: String::new(), ..past("b", "", "") };
    let again = same.clone();
    found(&mut h, vec![Event::Past { found: vec![other, untitled, same, again], is_cut: false }]);
    assert_eq!(candidates(&h), ["2027-01-02 00:00  Here", "(no title)"]);
}

/// 題は他人の書いたもののことがある。見えない文字を見せ、1 行に切る。
#[test]
fn a_title_is_made_safe_to_show() {
    let mut h = trusting();
    h.command(RESUME);
    let text = format!("a\nb\u{202e}c {}", "x".repeat(200));
    found(&mut h, vec![Event::Past { found: vec![past("a", &text, "")], is_cut: false }]);
    let shown = candidates(&h).remove(0);
    assert!(shown.starts_with("a b<U+202E>c x") && shown.ends_with('…'), "{shown}");
    assert_eq!(shown.chars().count(), 81);
}

#[test]
fn waiting_for_the_list_is_told() {
    let mut h = trusting();
    h.command(RESUME);
    assert_eq!(notice(&h).as_deref(), Some("[Asking Claude]"));
    h.type_text("x");
    assert_eq!(notice(&h).as_deref(), Some("[Asking Claude]"), "打っても残る");
    h.elapse();
    let slow = notice(&h).expect("a notice");
    assert!(slow.contains("may take a while") && slow.contains("C-g to cancel"), "{slow}");
    found(&mut h, vec![Event::Past { found: Vec::new(), is_cut: false }]);
    assert_eq!(notice(&h), Some(slow), "0 件のページは、終わりではない");
    // 答えが来ているなら、取り寄せてはいない
    let mut early = trusting();
    early.command(RESUME);
    found(&mut early, vec![Event::Past { found: Vec::new(), is_cut: false }]);
    early.elapse();
    assert_eq!(notice(&early).as_deref(), Some("[Asking Claude]"));
    found(&mut h, vec![two()]);
    assert_eq!(notice(&h), None);
    // 待っている間に閉じたら、遅れて来た時計は何もしない
    let mut h = trusting();
    h.command(RESUME).keys("C-g");
    let request = listing(&h)[0].0;
    assert!(is_cancelled(&h, request));
    h.elapse();
    found(&mut h, vec![two()]);
    assert_eq!((label(&h).as_str(), started(&h).len(), panes(&h).len()), ("", 0, 0), "何も変わらない");
}

#[test]
fn how_the_list_ends_is_told() {
    let none = "[No past conversations in this folder]";
    let mut h = trusting();
    h.command(RESUME);
    listed(&mut h, Ok(()));
    assert_eq!(notice(&h).as_deref(), Some(none));
    // 一覧を出せない
    let mut h = trusting();
    h.command(RESUME);
    listed(&mut h, Err("The agent cannot list past conversations".into()));
    assert_eq!((label(&h).as_str(), h.message()), ("", "The agent cannot list past conversations"));
    // わけは相手の書いたもの。1 行にして、見えない文字を見せる
    let mut h = trusting();
    h.command(RESUME);
    listed(&mut h, Err("a\nb\u{202e}".into()));
    assert_eq!(h.message(), "a b<U+202E>");
    // ページの上限で打ち切ったことは、終わりの返事が来ても残る
    for (found_some, told) in
        [(true, "[first 2 conversations]"), (false, "[Too many conversations to look through]")]
    {
        let mut h = trusting();
        h.command(RESUME);
        let Event::Past { found: all, .. } = two() else { panic!() };
        let all = if found_some { all } else { Vec::new() };
        found(&mut h, vec![Event::Past { found: all, is_cut: true }]);
        listed(&mut h, Ok(()));
        assert_eq!(notice(&h).as_deref(), Some(told));
    }
    // 途中で落ちたら、届いた分から選べる
    let mut h = trusting();
    h.command(RESUME);
    found(&mut h, vec![two()]);
    listed(&mut h, Err("The agent ended".into()));
    assert_eq!((notice(&h).as_deref(), candidates(&h).len()), (Some("[first 2 conversations]"), 2));
    // 多すぎれば、打ち切る
    let mut h = trusting();
    h.command(RESUME);
    let many = (0..600).map(|n| past(&n.to_string(), "x", "")).collect();
    found(&mut h, vec![Event::Past { found: many, is_cut: false }]);
    assert_eq!(notice(&h).as_deref(), Some("[first 500 conversations]"));
    let request = listing(&h)[0].0;
    assert!(is_cancelled(&h, request));
}

/// 一覧を見るだけでも、エージェントのプログラムが動く。
#[test]
fn the_folder_is_trusted_first() {
    let mut h = Harness::default();
    h.open("a.rs", "|");
    h.command(RESUME);
    assert!(label(&h).starts_with("Let Claude read"), "{}", label(&h));
    assert!(listing(&h).is_empty());
    h.keys("n");
    assert!(listing(&h).is_empty() && label(&h).is_empty());
    h.command(RESUME).keys("y");
    assert_eq!(listing(&h).len(), 1);
    assert!(label(&h).starts_with("Past conversation"), "{}", label(&h));
}

/// 今の会話のフォルダではなく、見ているもので決める。`C-u` なら選ぶ。
#[test]
fn the_folder_can_be_chosen() {
    let mut h = workspace(&["app", "lib"]);
    h.open("app/a.rs", "|");
    h.command(TOGGLE).keys("y C-x o");
    h.open("lib/b.rs", "|");
    h.command(RESUME).keys("y");
    assert_eq!(listing(&h).last().expect("a list").1, root().join("lib"));
    h.keys("C-g C-u M-x").type_text(RESUME).keys("Enter");
    assert_eq!(label(&h), "Work in folder: ");
    h.type_text("app").keys("Enter");
    assert_eq!(label(&h), format!("Past conversation in {}: ", root().join("app").display()));
    found(
        &mut h,
        vec![Event::Past {
            found: vec![Past { dir: root().join("app"), ..past("a", "A", "") }],
            is_cut: false,
        }],
    );
    h.keys("Enter");
    let (_, _, dir) = started(&h).last().expect("an agent").clone();
    assert_eq!((dir, openings(&h).last()), (root().join("app"), Some(&again("a", true))));
}

#[test]
fn listing_may_need_a_sign_in() {
    let sign_in = || Event::SignIn { methods: Vec::new(), reason: "Log in".into() };
    let mut h = trusting();
    h.command(RESUME);
    found(&mut h, vec![sign_in()]);
    assert_eq!(
        (label(&h).as_str(), started(&h).len(), panes(&h).len()),
        ("", 1, 2),
        "サイドバーが方法を見せる"
    );
    // 話した会話は、そのまま残す
    let mut h = talked();
    h.command(RESUME);
    found(&mut h, vec![sign_in()]);
    assert_eq!((label(&h).as_str(), started(&h).len()), ("", 1));
    assert!(h.message().contains("claude auth login"), "{}", h.message());
}

/// 閉じて尋ね直した後に、前の時計が鳴っても、まだ待たされていないと分かる。
#[test]
fn an_old_clock_does_not_speak_for_a_new_question() {
    let mut h = trusting();
    h.command(RESUME);
    let clock = |e: &Effect| if let Effect::Timer { request, .. } = e { Some(*request) } else { None };
    let old: Vec<_> = h.effects.iter().filter_map(clock).collect();
    assert!(!old.is_empty());
    h.keys("C-g").command(RESUME);
    old.into_iter().for_each(|request| h.answer_to(request, Reply::Elapsed, true));
    assert_eq!(notice(&h).as_deref(), Some("[Asking Claude]"));
}

/// 何か届いたら、終わりの返事だけでも、時計を止める。一覧も、会話も。
#[test]
fn the_clock_stops_when_something_comes() {
    type Answer = fn(&mut Harness);
    let ends: [(&str, Answer); 6] = [
        (RESUME, |h| listed(h, Ok(()))),
        (RESUME, |h| found(h, vec![two()])),
        (RESUME, |h| _ = h.keys("C-g")),
        (TOGGLE, |h| hear(h, vec![Event::Ready])),
        // 過去の会話を読み直している間は、まだ起きる途中
        (TOGGLE, |h| hear(h, vec![says("hello")])),
        (TOGGLE, |h| end(h, Ok(()))),
    ];
    for (n, (command, end)) in ends.into_iter().enumerate() {
        let mut h = trusting();
        h.command(command);
        let of = |e: &Effect| if let Effect::Timer { request, .. } = e { Some(*request) } else { None };
        let clock = h.effects.iter().filter_map(of).next_back().expect("a clock");
        end(&mut h);
        assert!(is_cancelled(&h, clock), "{n}");
    }
}

/// 開き終わらなかったものは、もう 1 度選べば、起こし直す。
#[test]
fn what_did_not_open_can_be_chosen_again() {
    for is_killed in [false, true] {
        let mut h = trusting();
        choosing(&mut h);
        h.keys("Enter");
        if is_killed {
            h.command("agent-stop");
        } else {
            end(&mut h, Err("The one before this has not ended yet: try again".into()));
        }
        choosing(&mut h);
        h.keys("Enter");
        assert_eq!(openings(&h), [again("new", true), again("new", true)], "{is_killed}");
    }
}

/// 送る前に選んだモードも、落ちて失わない。何も話していなければ、忘れたとも言わない。
#[test]
fn a_mode_chosen_before_the_first_message_comes_back() {
    let mut h = trusting();
    h.command(TOGGLE);
    hear(&mut h, vec![mode("code"), opened("s1", false, None), Event::Ready, mode("plan")]);
    let Event::Knobs(knobs) = mode("plan") else { panic!() };
    let expected = Opening::New { knobs };
    for _ in 0..2 {
        end(&mut h, Err("crashed".into()));
        h.type_text("x").keys("Enter");
        assert_eq!(openings(&h).last(), Some(&expected), "開く前にまた落ちても");
        assert!(!said(&h).contains("does not remember"), "{}", said(&h));
    }
    let lost = "Mode was plan, and now is code";
    hear(&mut h, vec![mode("code"), opened("s2", false, Some(lost)), Event::Ready]);
    assert!(told(&h).is_empty() && said(&h).contains(lost), "{}", said(&h));
}

#[test]
fn the_past_flows_in_and_goes_on() {
    let mut h = trusting();
    choosing(&mut h);
    h.keys("Enter");
    assert_eq!(said(&h), "Loading the conversation…");
    assert_eq!(title(&h), "Claude  Fix the parser");
    // 済むまでは見せず、依頼は待たせる
    h.type_text("go on").keys("Enter");
    let user = Event::Said { who: agent::Speaker::User, message: None, text: "earlier".into() };
    let tool = Event::Tool(ToolChange { id: "t".into(), title: Some("Ran".into()), ..ToolChange::default() });
    let plan = Event::Plan(vec![agent::Step { text: "a step".into(), state: agent::StepState::Running }]);
    hear(&mut h, vec![user, says("before"), tool, plan]);
    assert!(!said(&h).contains("before") && told(&h).is_empty(), "{}", said(&h));
    hear(&mut h, vec![opened("new", true, None), Event::Ready]);
    let all = said(&h);
    assert!(all.contains("earlier") && all.contains("before") && !all.contains("does not remember"), "{all}");
    assert!(!all.contains("a step"), "前の話の計画は、もう進まない: {all}");
    assert_eq!(told(&h), [Wish::Say("go on".into())]);
}

/// 並べ直しを頼むのは、開き終わったときだけ。
#[test]
fn loading_does_not_draw_each_piece() {
    let mut h = trusting();
    choosing(&mut h);
    h.keys("Enter");
    h.hold = true;
    for n in 0..20 {
        hear(&mut h, vec![says(&n.to_string())]);
    }
    assert!(h.held.is_empty(), "{:?}", h.held.len());
    hear(&mut h, vec![opened("new", true, None), Event::Ready]);
    assert_eq!(h.held.len(), 1);
}

#[test]
fn a_past_that_cannot_be_opened_starts_anew() {
    let mut h = trusting();
    choosing(&mut h);
    h.keys("Enter").type_text("do that").keys("Enter");
    hear(&mut h, vec![says("half"), opened("s2", false, Some("Not found")), Event::Ready]);
    let all = said(&h);
    assert!(!all.contains("half"), "流れ込んだ分は捨てる: {all}");
    assert!(all.contains("Not found") && all.contains("does not remember"), "{all}");
    assert_eq!((told(&h).len(), message(&h).as_str()), (0, "do that"), "前の話を知らない相手に送らない");
    assert_eq!(title(&h), "Claude");
    h.keys("Enter");
    assert_eq!(told(&h), [Wish::Say("do that".into())], "もう 1 度送れば届く");
}

/// 働いていれば、止めずに残す。今の会話を選んだら、起こさずに見せる。
#[test]
fn a_working_agent_is_not_stopped_silently() {
    let mut h = talked();
    h.type_text("more").keys("Enter");
    choosing(&mut h);
    h.keys("Enter");
    assert_eq!(openings(&h).last(), Some(&again("new", true)));
    assert!(!is_cancelled(&h, started(&h)[0].0));
    assert_eq!(h.message(), "Claude keeps working: C-c C-b goes back to it");
    let mut h = talked();
    h.type_text("more").keys("Enter").command(TOGGLE).command(RESUME);
    found(&mut h, vec![Event::Past { found: vec![past("s1", "This one", "")], is_cut: false }]);
    h.keys("Enter");
    assert_eq!((label(&h).as_str(), started(&h).len(), panes(&h).len()), ("", 1, 2));
}

/// 書きかけは持って行く。待たせた依頼は、残した会話が送る。
#[test]
fn unsent_words_stay() {
    let mut h = talked();
    h.type_text("one").keys("Enter").type_text("two").keys("Enter").type_text("half");
    choosing(&mut h);
    h.keys("Enter");
    assert_eq!(message(&h), "half");
    let first = started(&h)[0].0;
    h.answer_to(first, Reply::Agent(vec![finished()]), false);
    assert_eq!((told(&h).last(), message(&h).as_str()), (Some(&Wish::Say("two".into())), "half"));
}

/// 落ちたか、自分で終わらせた後は、同じ会話を、話せていたときの設定で開く。
#[test]
fn a_dead_agent_comes_back_to_the_same_talk() {
    for is_killed in [false, true] {
        let mut h = talked();
        hear(&mut h, vec![mode("plan")]);
        if is_killed {
            h.type_text("x").keys("Enter").command("agent-stop").command("agent-stop");
        } else {
            end(&mut h, Err("crashed".into()));
        }
        h.type_text("go on").keys("Enter");
        let Event::Knobs(knobs) = mode("plan") else { panic!() };
        let expected = Opening::Again { id: "s1".into(), replays: false, knobs };
        assert_eq!(openings(&h).last(), Some(&expected), "{is_killed}");
        // 戻し終わる前に標準の値を教えてきて、また落ちても、覚えているものは変わらない
        hear(&mut h, vec![mode("code")]);
        end(&mut h, Err("crashed".into()));
        h.keys("Enter");
        assert_eq!(openings(&h).last(), Some(&expected), "{is_killed}");
        hear(&mut h, vec![mode("plan"), opened("s1", true, None), Event::Ready]);
        assert!(said(&h).contains("Done it") && !said(&h).contains("does not remember"), "{}", said(&h));
        assert!(told(&h).contains(&Wish::Say("go on".into())));
    }
}

/// 前と違うモードで続けると、尋ねずに書き換えることがある。
#[test]
fn a_lost_mode_holds_the_message() {
    let mut h = talked();
    end(&mut h, Err("crashed".into()));
    h.type_text("go on").keys("Enter").command(TOGGLE);
    hear(&mut h, vec![opened("s1", true, Some("Mode was plan, and now is code")), Event::Ready]);
    let mark = h.frame().windows[0].mode_line.segments().concat().iter().any(|s| s.text == "[Claude failed]");
    assert!(mark, "隠していても気付く");
    h.command(TOGGLE);
    assert!(said(&h).contains("Mode was plan") && said(&h).contains("Done it"), "{}", said(&h));
    assert_eq!((told(&h).len(), message(&h).as_str()), (1, "go on"));
}

/// 相手の記録は、初めの依頼で作られる。別のエージェントは、前の会話を知らない。
#[test]
fn what_was_never_recorded_starts_anew() {
    let mut h = trusting();
    h.command(TOGGLE);
    hear(&mut h, vec![opened("s1", false, None), Event::Ready]);
    end(&mut h, Ok(()));
    h.type_text("x").keys("Enter");
    assert_eq!(openings(&h), [Opening::default(), Opening::default()]);
    let mut h = talked();
    end(&mut h, Ok(()));
    h.execute("set-agent", &["Codex"]).type_text("x").keys("Enter");
    assert_eq!(openings(&h).last(), Some(&Opening::default()));
    let all = super::text_of(&h, "Codex");
    assert!(all.contains("does not remember") && all.contains("Done it"), "{all}");
    let mut h = talked();
    h.command("agent-new-conversation");
    assert_eq!(openings(&h).last(), Some(&Opening::default()));
}

/// 流れ込んでいる途中で終わったら、その分を捨て、次に初めから流し込み直す。
#[test]
fn an_interrupted_past_is_loaded_again() {
    for is_killed in [false, true] {
        let mut h = trusting();
        choosing(&mut h);
        h.keys("Enter");
        hear(&mut h, vec![says("half")]);
        if is_killed {
            h.command("agent-stop");
        } else {
            end(&mut h, Err("crashed".into()));
        }
        assert!(!said(&h).contains("half"), "{}", said(&h));
        h.type_text("go").keys("Enter");
        assert_eq!(openings(&h), [again("new", true), again("new", true)], "{is_killed}");
    }
}

/// 起こすのに時間が掛かれば、わけを 1 度だけ足す。
#[test]
fn a_slow_start_is_explained() {
    let mut h = trusting();
    h.command(TOGGLE);
    h.elapse();
    assert!(said(&h).contains("may take a while") && said(&h).contains("C-c C-c"), "{}", said(&h));
    hear(&mut h, vec![Event::Ready]);
    assert!(!said(&h).contains("may take a while"));
    // 前の話が届き始めたら、もう取り寄せていない
    let mut h = trusting();
    choosing(&mut h);
    h.keys("Enter").elapse();
    assert!(said(&h).contains("may take a while"), "{}", said(&h));
    hear(&mut h, vec![says("before")]);
    assert_eq!(said(&h), "Loading the conversation…");
    // 済んだ後に時間が来ても、何も言わない
    let mut h = ready();
    h.elapse();
    assert!(!said(&h).contains("may take a while"));
}

#[test]
fn the_title_follows_the_agent() {
    let mut h = talked();
    hear(&mut h, vec![Event::Titled("Fix\nit".into()), Event::Usage { used: 1, size: 4 }]);
    assert_eq!(title(&h), "Claude  Fix it  25%");
    h.command(TOGGLE);
    hear(&mut h, vec![asks(1)]);
    assert!(!format!("{:?}", h.frame().windows[0].mode_line).contains("Fix it"), "隠していれば出さない");
    h.command(TOGGLE);
    hear(&mut h, vec![Event::Titled(String::new())]);
    assert_eq!(title(&h), "Claude  25%");
}

#[test]
fn an_empty_talk_tells_the_other_keys() {
    let h = ready();
    assert!(said(&h).contains("C-c I") && said(&h).contains("C-c C-l"), "{}", said(&h));
}

/// 一覧を出している間に信頼を取り消したら、選んでも起こさない。
#[test]
fn a_past_conversation_is_not_opened_in_a_folder_that_is_no_longer_trusted() {
    let mut h = ready();
    choosing(&mut h);
    h.editor.configure(settings::Settings::default());
    h.keys("Enter");
    assert_eq!(started(&h).len(), 1, "{}", h.message());
}
