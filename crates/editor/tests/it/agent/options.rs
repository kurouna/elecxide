//! エージェントと、その設定を選ぶこと。

use agent::{Choice, Event, Knob, Order as Wish};
use testkit::Harness;

use super::{TOGGLE, hear, panes, ready, started, told, trusting};

fn knob(id: &str, value: &str) -> Knob {
    let choice = |id: &str| Choice { id: id.into(), name: format!("The {id}"), about: String::new() };
    Knob {
        id: id.into(),
        name: id.to_uppercase(),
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
    let shown: Vec<_> = panes(&h)[1].mode_line.choices.iter().map(|(_, text)| text.clone()).collect();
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
