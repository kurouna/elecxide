//! エージェントと、その設定を選ぶこと。

use agent::{Choice, Event, Knob, Order as Wish, Role};
use testkit::Harness;

use super::{TOGGLE, asks, finished, hear, panes, ready, started, told, trusting};

fn knob(id: &str, value: &str) -> Knob {
    let choice = |id: &str| Choice { id: id.into(), name: format!("The {id}"), about: String::new() };
    Knob {
        id: id.into(),
        name: id.to_uppercase(),
        role: match id {
            "model" => Role::Model,
            "mode" => Role::Mode,
            _ => Role::Other,
        },
        value: value.into(),
        choices: vec![choice("x"), choice("y")],
    }
}

/// 何の設定かを知らなくても選べる。
#[test]
fn options_are_chosen_by_name() {
    let mut h = ready();
    h.command("agent-set-option");
    assert_eq!(h.message(), "The agent has no options to choose");
    hear(&mut h, vec![Event::Knobs(vec![knob("model", "x"), knob("mode", "y")])]);
    let shown: Vec<_> = panes(&h)[1].mode_line.choices.iter().map(|c| c.text.clone()).collect();
    assert_eq!(shown, ["The x", "The y"]);
    h.command("agent-set-option").type_text("MODEL");
    h.keys("Enter");
    h.type_text("The y").keys("Enter");
    let turn = |knob: &str, value: &str| Wish::Turn { knob: knob.into(), value: value.into() };
    assert_eq!(told(&h), [turn("model", "y")]);
    h.command("agent-set-option").keys("ArrowDown ArrowDown Enter ArrowUp Enter");
    assert_eq!(told(&h).last(), Some(&turn("mode", "x")), "今の値から選び始める");
}

#[test]
fn the_context_left_is_shown() {
    let mut h = ready();
    hear(&mut h, vec![Event::Usage { used: 50, size: 200 }]);
    assert_eq!(panes(&h)[0].mode_line.name, "Claude  25%");
    hear(&mut h, vec![Event::Usage { used: 50, size: 0 }]);
    assert_eq!(panes(&h)[0].mode_line.name, "Claude");
}

/// 今できることだけを、キーと一緒に出す。
#[test]
fn what_can_be_done_now_is_shown_with_its_key() {
    let mut h = ready();
    let actions =
        |h: &Harness| panes(h)[1].mode_line.actions.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>();
    hear(&mut h, vec![Event::Knobs(vec![knob("model", "x")])]);
    assert_eq!(actions(&h), ["Enter send"]);
    h.type_text("go").keys("Enter");
    assert_eq!(actions(&h), ["C-c C-c stop"]);
    hear(&mut h, vec![asks(1)]);
    assert_eq!(actions(&h), ["C-c C-a allow", "C-c C-r deny"]);
    assert!(panes(&h)[1].mode_line.choices.is_empty(), "狭いので、答え方だけを出す");
    h.keys("C-c C-r");
    hear(&mut h, vec![finished()]);
    assert_eq!((actions(&h), panes(&h)[1].mode_line.choices.len()), (vec!["Enter send".to_owned()], 1));
}

/// 使う人が足したエージェントも、同じ名前なら使う人の行も、選べる。
#[test]
fn agents_of_your_own_can_be_chosen() {
    let mut h = trusting();
    h.execute("set-agent-servers", &[r#"{"Mine": "mine --acp", "Codex": "my-codex"}"#]);
    for (name, line) in [("Mine", "mine --acp"), ("Codex", "my-codex")] {
        h.execute("agent-select", &[name]).command(TOGGLE);
        assert_eq!(started(&h).last().map(|(_, line, _)| line.as_str()), Some(line));
        h = trusting_with(h);
    }
}

/// 前のものを片付けて、もう 1 度始められるようにする。
fn trusting_with(mut h: Harness) -> Harness {
    super::end(&mut h, Ok(()));
    h.command(TOGGLE);
    h
}

/// サイドバーは狭い。値だけでは分からないものは出さず、入りきらなければ、どこまで任せているかを最後まで残す。
#[test]
fn only_the_model_and_the_mode_are_shown_and_the_mode_stays_longest() {
    let mut h = ready();
    let all = ["mode", "effort", "fast", "model"].map(|id| knob(id, if id == "mode" { "y" } else { "x" }));
    hear(&mut h, vec![Event::Knobs(all.into())]);
    let line = panes(&h)[1].mode_line.clone();
    let shown = |most: u8| {
        let [_, mut right] = line.segments();
        editor::drop_segments(&mut right, most);
        right.into_iter().map(|s| s.text).collect::<Vec<_>>()
    };
    assert_eq!(shown(u8::MAX), ["The x", "The y", "Enter send"]);
    // 止め方や送り方は、モデルの名前より大事
    assert_eq!((shown(3).join(" "), shown(2).join(" ")), ("The y Enter send".into(), "The y".into()));
    h.command("agent-set-option").type_text("EFFORT").keys("Enter").type_text("The y").keys("Enter");
    assert_eq!(told(&h), [Wish::Turn { knob: "effort".into(), value: "y".into() }], "ほかのものも選べる");
}

/// 説明は、選んでいる設定のものを見せる。値は、設定ごとに同じ名前のことがある。
#[test]
fn choices_are_explained_for_the_option_being_chosen() {
    let mut h = ready();
    let told = |id: &str, about: &str| Knob {
        choices: vec![Choice { id: "auto".into(), name: "Auto".into(), about: about.into() }],
        ..knob(id, "auto")
    };
    hear(&mut h, vec![Event::Knobs(vec![told("model", "Picks a model"), told("mode", "Does not ask")])]);
    h.command("agent-set-option").type_text("MODE:").keys("Enter");
    let editor::Bottom::Prompt { popup, .. } = h.frame().bottom else { panic!() };
    assert_eq!(popup.notes[0][0], "Does not ask");
    // 会話からも選べる
    h.keys("C-g C-x o C-x o");
    let mut h = ready();
    hear(&mut h, vec![Event::Knobs(vec![knob("model", "x")])]);
    h.keys("C-c i C-c i").command("agent-set-option");
    assert!(h.editor.prompt().is_some());
}

/// 残すのは、どこまで任せているかで、最後にあるものではない。
#[test]
fn a_model_alone_gives_way_to_what_can_be_done() {
    let mut h = ready();
    hear(&mut h, vec![Event::Knobs(vec![knob("model", "x")])]);
    let [_, mut right] = panes(&h)[1].mode_line.segments();
    editor::drop_segments(&mut right, 3);
    assert_eq!(right.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Enter send"]);
}

/// 設定の名前も説明も、相手の書いたもの。行を崩さず、見えない文字を見せ、長さを限る。値は、そのまま返す。
#[test]
fn what_the_agent_calls_its_options_is_made_safe_to_show() {
    let odd = |text: &str| format!("{text}\n\u{202e}{}", "x".repeat(300));
    let choice = Choice { id: "raw\nid".into(), name: odd("Value"), about: odd("About") };
    let knob = Knob { name: odd("Name"), choices: vec![choice], ..knob("model", "raw\nid") };
    let unknown = Knob { value: odd("gone"), ..self::knob("mode", "x") };
    let mut h = ready();
    hear(&mut h, vec![Event::Knobs(vec![knob, unknown])]);
    let is_safe = |text: &str| {
        !text.contains(['\n', '\u{202e}']) && text.chars().count() <= 2 * (constants::agent::TITLE_CHARS + 2)
    };
    let all = panes(&h)[1].mode_line.choices.clone();
    assert!(all.len() == 2 && all.iter().all(|c| is_safe(&c.text)), "{all:?}");
    let popup = |h: &Harness| {
        let editor::Bottom::Prompt { popup, label, .. } = h.frame().bottom else { panic!("no question") };
        assert!(is_safe(&label), "{label:?}");
        popup
    };
    h.command("agent-set-option");
    assert!(popup(&h).items.iter().all(|item| is_safe(item)), "{:?}", popup(&h).items);
    h.type_text("Name").keys("Enter");
    let shown = popup(&h);
    assert!(shown.items.iter().all(|item| is_safe(item)), "{:?}", shown.items);
    assert!(shown.notes.iter().flatten().all(|note| is_safe(note)), "{:?}", shown.notes);
    h.keys("Enter");
    assert_eq!(told(&h), [Wish::Turn { knob: "model".into(), value: "raw\nid".into() }]);
}
