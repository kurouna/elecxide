//! 出し入れと、始まりと終わり。

use agent::{Event, Order as Wish};
use editor::{Bottom, Effect, HostEvent, Input};
use serde_json::json;
use testkit::{Harness, SIZES, root};

use super::{TOGGLE, end, finished, hear, message, panes, ready, said, says, started, talk, told, trusting};

#[test]
fn it_opens_beside_the_text_with_the_message_below_the_talk() {
    let h = ready();
    let shown = panes(&h);
    let [above, below] = &shown[..] else { panic!("{}", shown.len()) };
    assert!(above.mode_line.name == "Claude" && below.mode_line.name == "Message" && below.is_active);
    assert!(above.rect.x > 0. && above.rect.x == below.rect.x, "右に出る");
    assert!(above.rect.height > below.rect.height * 2., "会話の方が高い");
    assert_eq!((above.mode_line.pinned, below.mode_line.pinned), (Some(false), None));
    assert!(h.editor.accepts_text());
    assert_eq!(started(&h)[0].2, root());
    assert!(said(&h).starts_with("Ready."));
}

#[test]
fn a_folder_is_asked_about_once() {
    let mut h = Harness::default();
    h.open("a.rs", "|");
    h.command(TOGGLE);
    let Bottom::Prompt { label, popup, .. } = h.frame().bottom else { panic!("no question") };
    assert!(label.starts_with("Let Claude read, change and run things"), "{label}");
    // どこで、何を起こすのか。問いの 1 行には収まらない
    let [folder, command] = &popup.items[..] else { panic!("{:?}", popup.items) };
    assert!(folder.ends_with(&root().display().to_string()) && command.contains("npx"), "{popup:?}");
    h.keys("n");
    assert!(started(&h).is_empty() && panes(&h).is_empty());
    h.command(TOGGLE).keys("y");
    assert_eq!((started(&h).len(), panes(&h).len()), (1, 2));
    let is_kept = |e: &Effect| matches!(e, Effect::Include { key: "agentTrustedFolders", item } if *item == json!(root()));
    assert!(h.effects.iter().any(is_kept));
    end(&mut h, Err("x".into()));
    h.command("agent-new-conversation");
    assert_eq!((h.editor.prompt(), started(&h).len()), (None, 2));
}

/// 何を許すのかは、狭くても終わりまで読める。
#[test]
fn what_is_asked_can_be_read_in_a_narrow_window() {
    let mut h = Harness::default();
    h.open("a.rs", "|");
    let shown = |h: &Harness| {
        let Bottom::Prompt { popup, .. } = h.frame().bottom else { panic!("no question") };
        assert!(!popup.is_choice);
        popup.items
    };
    h.command(TOGGLE);
    let whole = shown(&h);
    let _ = h.send(Input::Resize { width: 16., height: 24., line_height: 1., sizes: SIZES });
    let narrow = shown(&h);
    assert!(narrow.len() > 2 && narrow.iter().all(|row| row.chars().count() <= 14), "{narrow:?}");
    assert_eq!(narrow.concat(), whole.concat());
    let _ = h.send(Input::Resize { width: 16., height: 5., line_height: 1., sizes: SIZES });
    let cut = shown(&h);
    assert_eq!((cut.len(), cut.last().map(String::as_str)), (4, Some("…")), "入りきらなければ、そう分かる");
}

/// 隠しても、話も書きかけの依頼も残り、仕事は続く。
#[test]
fn hiding_it_ends_nothing() {
    let mut h = ready();
    h.type_text("draft");
    hear(&mut h, vec![says("hello")]);
    h.command(TOGGLE);
    assert!(panes(&h).is_empty() && h.editor.buffer().name == "a.rs");
    hear(&mut h, vec![says(" again"), finished()]);
    assert_eq!(h.message(), "Claude has finished", "見えない間は、知らせる");
    h.command(TOGGLE);
    assert_eq!((said(&h).as_str(), message(&h).as_str(), started(&h).len()), ("hello again", "draft", 1));
    h.type_text("s");
    assert_eq!(message(&h), "drafts", "カーソルも残る");
    let names: Vec<_> = h.editor.buffers().map(|(_, b)| b.name.clone()).collect();
    assert!(!names.iter().any(|n| n == "Message" || n == "Agent"), "バッファの一覧には出ない: {names:?}");
}

#[test]
fn a_new_conversation_forgets_the_old_one() {
    let mut h = ready();
    let later = agent::Later::Listed;
    let opened = Event::Opened { id: "s1".into(), remembers: false, holds: None, later };
    hear(&mut h, vec![opened, Event::Ready]);
    h.type_text("a").keys("Enter");
    hear(&mut h, vec![says("old"), super::finished()]);
    let old = started(&h)[0].0;
    h.command("agent-new-conversation");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == old)));
    assert_eq!((started(&h).len(), said(&h).as_str()), (2, "Starting…"));
}

/// 相手が終わっても、書いてあるものは無くならず、次に送れば起き直す。
#[test]
fn an_agent_that_ends_can_be_started_again() {
    let mut h = ready();
    h.type_text("a").keys("Enter").type_text("b").keys("Enter");
    end(&mut h, Err("The agent ended (exit code 1):\noops".into()));
    assert!(talk(&h).ends_with("oops"), "{}", talk(&h));
    assert_eq!(message(&h), "b", "送っていないものは戻る");
    h.keys("Enter");
    assert_eq!(started(&h).len(), 2);
    assert!(talk(&h).contains("does not remember"));
    hear(&mut h, vec![Event::Ready]);
    assert_eq!(told(&h).last(), Some(&Wish::Say("b".into())));
}

#[test]
fn what_is_written_twice_in_different_cases_is_one_agent() {
    let mut h = trusting();
    h.execute("set-agent-servers", &[r#"{"claude": "my-claude"}"#]).command("agent-select");
    let editor::Bottom::Prompt { popup, .. } = h.frame().bottom else { panic!() };
    assert_eq!(popup.items.iter().filter(|name| name.eq_ignore_ascii_case("claude")).count(), 1);
    assert_eq!(popup.notes[0][0], "my-claude");
    h.keys("C-g").command(TOGGLE);
    assert_eq!(started(&h)[0].1, "my-claude");
    // 使う人が 2 つ書いたら、書いたとおりのほうを選ぶ
    let mut h = trusting();
    h.execute("set-agent-servers", &[r#"{"claude": "small", "Claude": "large"}"#]);
    h.execute("agent-select", &["Claude"]).command(TOGGLE);
    assert_eq!(started(&h)[0].1, "large");
}

/// 終わった会話のものを、見せ続けない。
#[test]
fn what_belonged_to_an_ended_agent_is_gone() {
    let mut h = ready();
    let step = agent::Step { text: "PLANNED".into(), state: agent::StepState::Waiting };
    let knob = agent::Knob {
        id: "m".into(),
        name: "Model".into(),
        role: agent::Role::Model,
        value: "a".into(),
        choices: vec![agent::Choice { id: "a".into(), name: "A".into(), about: String::new() }],
    };
    let news = vec![Event::Knobs(vec![knob]), Event::Usage { used: 1, size: 2 }, Event::Plan(vec![step])];
    hear(&mut h, news);
    assert!(talk(&h).contains("PLANNED"));
    end(&mut h, Ok(()));
    let lines: Vec<_> = panes(&h).into_iter().map(|w| w.mode_line).collect();
    assert_eq!((lines[0].name.as_str(), lines[1].choices.len()), ("Claude", 0));
    assert!(!talk(&h).contains("PLANNED"));
    assert_eq!(h.command("agent-set-option").message(), "The agent has no options to choose");
}

/// Windows のほかでは、`//server` はこの PC の `/server` のこと。
#[cfg(windows)]
#[test]
fn network_folders_are_refused() {
    let mut h = trusting();
    h.open("//server/share/a.rs", "|");
    h.command(TOGGLE);
    assert_eq!(
        (h.message(), started(&h).len()),
        // 選べるフォルダが無い
        ("Agents do not work in network folders: add a local one with M-x add-folder-to-workspace first", 0)
    );
}

#[test]
fn unknown_agents_are_refused() {
    let mut h = trusting();
    h.execute("agent-select", &["Codex"]).command(TOGGLE);
    assert!(started(&h)[0].1.contains("codex"));
    let mut h = trusting();
    h.execute("set-agent", &["Nobody"]).command(TOGGLE);
    assert!(h.message().contains("No agent is called Nobody") && started(&h).is_empty());
}

/// 出したままにしておくと、次に起動したときも出る。エージェントは、頼むまで起こさない。
#[test]
fn a_pinned_panel_comes_back_without_starting_anything() {
    let mut h = Harness::default();
    let state = json!({ "pinnedPanels": ["agent"] });
    h.editor.restore(state.as_object().expect("an object"));
    let _ = h.send(Input::Host(HostEvent::Activated(true)));
    assert_eq!((panes(&h).len(), started(&h).len()), (2, 0));
    assert!(talk(&h).contains("Not running"), "{}", talk(&h));
}

/// サイドバーを選んでいても、閉じるのは本文のほう。会話は消えず、仕事も続く。
#[test]
fn closing_a_buffer_from_the_sidebar_keeps_the_conversation() {
    for pane in [0, 1] {
        let mut h = ready();
        h.type_text("go").keys("Enter");
        let window = panes(&h)[pane].id;
        let _ = h.send(Input::Click { window, x: 1., y: 0.5, extend: false, clicks: 1 });
        h.command("kill-buffer-and-window");
        h.execute("kill-buffer", &["Message"]);
        let agent = started(&h)[0].0;
        assert!(!h.effects.iter().any(|e| matches!(e, Effect::Cancel(gone) if *gone == agent)), "{pane}");
        hear(&mut h, vec![says("still here")]);
        assert!(talk(&h).contains("still here"), "{pane}: {}", talk(&h));
    }
}

/// サイドバーを開かない人には、何も起こらない。
#[test]
fn nothing_about_agents_happens_until_the_sidebar_is_opened() {
    let mut h = trusting();
    h.type_text("x").keys("C-n C-x C-s C-x 2 C-x o M-x").type_text("agent").keys("C-g C-x C-c");
    assert!(started(&h).is_empty() && told(&h).is_empty() && panes(&h).is_empty());
    assert!(h.frame().notice.is_none() && !h.effects.iter().any(|e| matches!(e, Effect::Notify { .. })));
    let names = |e: &Effect| format!("{e:?}").contains("Agent");
    assert!(!h.effects.iter().any(names), "{:?}", h.effects);
}
