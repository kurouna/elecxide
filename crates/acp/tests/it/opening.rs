//! 前の会話の続きを開く。

use agent::{Choice, Event, Knob, Later, Opening, Order, Role, Speaker};
use serde_json::{Value, json};

use crate::{Peer, session};

const KEYS: [&str; 4] = ["load", "resume", "options", "list"];

/// できることを名乗って挨拶した所。
fn greeted(opening: Opening, can: &[&str]) -> Peer {
    let mut peer = Peer::with(opening);
    assert!(can.iter().all(|name| KEYS.contains(name)));
    let mut session = json!({});
    for name in can.iter().filter(|name| **name != "load") {
        session[*name] = json!({});
    }
    peer.reply(json!({
        "protocolVersion": 1,
        "authMethods": [{ "id": "web", "name": "Log in" }],
        "agentCapabilities": { "loadSession": can.contains(&"load"), "sessionCapabilities": session },
    }));
    peer
}

fn knob(id: &str, role: Role, value: &str) -> Knob {
    let choice = |id: &str| Choice { id: id.into(), name: id.to_uppercase(), about: String::new() };
    Knob {
        id: id.into(),
        name: id.into(),
        role,
        value: value.into(),
        choices: vec![choice("a"), choice("b")],
    }
}

fn again(replays: bool, knobs: Vec<Knob>) -> Opening {
    Opening::Again { id: "s1".into(), replays, knobs }
}

/// 相手の教える設定。
fn options(values: &[(&str, &str)]) -> Value {
    let option = |(id, value): &(&str, &str)| {
        json!({ "id": id, "name": id, "category": id, "type": "select", "currentValue": value,
            "options": [{ "value": "a", "name": "A" }, { "value": "b", "name": "B" }] })
    };
    values.iter().map(option).collect()
}

fn opened(remembers: bool, holds: Option<&str>) -> Event {
    Event::Opened { id: "s1".into(), remembers, holds: holds.map(str::to_owned), later: Later::ById }
}

fn said(kind: &str) -> Value {
    json!({ "sessionUpdate": kind, "content": { "type": "text", "text": "x" } })
}

/// 終わった後で、もう 1 度開けるか。一覧に出ても、開けなければ意味が無い。
#[test]
fn whether_it_can_be_opened_again_is_told() {
    let cases: &[(&[&str], Later)] = &[
        (&[], Later::Never),
        (&["list"], Later::Never),
        (&["options"], Later::Never),
        (&["load"], Later::ById),
        (&["resume"], Later::ById),
        (&["load", "list"], Later::Listed),
        (&["resume", "list"], Later::Listed),
    ];
    for (can, expected) in cases {
        let mut peer = greeted(Opening::default(), can);
        peer.reply(json!({ "sessionId": "s1" }));
        let told = peer.events.iter().find_map(|event| match event {
            Event::Opened { later, .. } => Some(*later),
            _ => None,
        });
        assert_eq!(told, Some(*expected), "{can:?}");
    }
}

#[test]
fn what_is_sent_depends_on_what_the_agent_can_do() {
    type Case = (bool, &'static [&'static str], &'static str);
    let cases: &[Case] = &[
        (true, &["load", "resume"], "session/load"),
        (true, &["load"], "session/load"),
        (true, &["resume"], "session/resume"),
        (false, &["load", "resume"], "session/resume"),
        (false, &["load"], "session/load"),
        (true, &[], "session/new"),
        (false, &[], "session/new"),
    ];
    for (replays, can, method) in cases {
        let peer = greeted(again(*replays, Vec::new()), can);
        assert_eq!(peer.last()["method"], *method, "{replays} {can:?}");
        let id = (*method != "session/new").then_some("s1");
        assert_eq!(peer.last()["params"]["sessionId"].as_str(), id);
        assert_eq!(peer.last()["params"]["cwd"], "/work");
    }
}

/// 前の話は、返事より先に届く。返事に、会話の番号は無い。
#[test]
fn what_was_said_arrives_before_the_reply() {
    let story = ["user_message_chunk", "agent_message_chunk", "agent_thought_chunk"];
    for replays in [true, false] {
        let mut peer = greeted(again(replays, Vec::new()), &["load"]);
        for kind in story {
            assert_eq!(peer.update(said(kind)).len(), usize::from(replays), "{kind}");
        }
        let tool = json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "title": "Run" });
        assert_eq!(peer.update(tool).len(), usize::from(replays));
        let plan = json!({ "sessionUpdate": "plan", "entries": [] });
        assert_eq!(peer.update(plan).len(), usize::from(replays));
        // 話でないものは、いつも取り込む
        let usage = json!({ "sessionUpdate": "usage_update", "used": 1, "size": 2 });
        assert_eq!(peer.update(usage), [Event::Usage { used: 1, size: 2 }]);
        let title = json!({ "sessionUpdate": "session_info_update", "title": "Fix it" });
        assert_eq!(peer.update(title), [Event::Titled("Fix it".into())]);
        let offer = json!({ "sessionUpdate": "available_commands_update", "availableCommands": [
            { "name": "review", "description": "Look at the changes", "input": { "hint": "what" } },
            { "name": "plan" },
            { "description": "no name" },
        ] });
        let choice =
            |name: &str, about: &str| Choice { id: name.into(), name: name.into(), about: about.into() };
        let offered = vec![choice("review", "Look at the changes"), choice("plan", "")];
        assert_eq!(peer.update(offer), [Event::Commands(offered)]);
        peer.reply(json!({}));
        assert_eq!(peer.events, [opened(true, None), Event::Ready]);
        // 開いた後は、自分の依頼のこだまを取り込まない
        assert_eq!(peer.update(said("user_message_chunk")), []);
        assert_eq!(peer.update(said("agent_message_chunk")).len(), 1);
        assert_eq!(peer.tell(Order::Say("go".into()))["params"]["sessionId"], "s1");
    }
}

#[test]
fn the_users_own_words_come_back_when_loading() {
    let mut peer = greeted(again(true, Vec::new()), &["load"]);
    let expected = Event::Said { who: Speaker::User, message: None, text: "x".into() };
    assert_eq!(peer.update(said("user_message_chunk")), [expected]);
}

/// いくら教えられても、選べるだけにする。
#[test]
fn commands_are_cut_at_a_limit() {
    let mut peer = Peer::ready(session());
    let all: Vec<_> = (0..600).map(|n| json!({ "name": format!("c{n}") })).collect();
    let told = peer.update(json!({ "sessionUpdate": "available_commands_update", "availableCommands": all }));
    let [Event::Commands(kept)] = &told[..] else { panic!("{told:?}") };
    assert_eq!((kept.len(), kept[499].name.as_str()), (500, "c499"));
    let none = json!({ "sessionUpdate": "available_commands_update", "availableCommands": [] });
    assert_eq!(peer.update(none), [Event::Commands(Vec::new())]);
}

#[test]
fn a_title_can_be_taken_away() {
    let mut peer = Peer::ready(session());
    let none = json!({ "sessionUpdate": "session_info_update", "title": null });
    assert_eq!(peer.update(none), [Event::Titled(String::new())]);
    let other = json!({ "sessionUpdate": "session_info_update", "updatedAt": "2027-01-02T00:00:00Z" });
    assert_eq!(peer.update(other), [], "書いていなければ、前のまま");
}

/// 開き終わる前に届いた問いは、前の話の中のもの。依頼も、まだ送らない。
#[test]
fn nothing_is_asked_or_sent_before_it_is_open() {
    let mut peer = greeted(again(true, Vec::new()), &["load"]);
    peer.events.clear();
    let loading = peer.last()["id"].clone();
    peer.ask(json!(7));
    assert_eq!(peer.last()["result"]["outcome"]["outcome"], "cancelled");
    assert_eq!(peer.events, []);
    let count = peer.sent.len();
    for order in [Order::Say("x".into()), Order::Stop] {
        let acts = agent::Driver::tell(&mut peer.client, order);
        peer.run(acts);
    }
    assert_eq!(peer.sent.len(), count);
    peer.events.clear();
    peer.say(json!({ "jsonrpc": "2.0", "id": loading, "result": null }));
    assert_eq!(peer.events, [opened(true, None), Event::Ready]);
}

#[test]
fn an_agent_that_cannot_show_the_past_says_so() {
    let mut peer = greeted(again(true, Vec::new()), &["resume"]);
    peer.reply(json!({}));
    assert!(
        matches!(&peer.events[..], [Event::Opened { remembers: true, holds: None, .. }, Event::Failed(why), Event::Ready] if why.contains("cannot show"))
    );
    let mut peer = greeted(again(false, Vec::new()), &["resume"]);
    peer.reply(json!({}));
    assert_eq!(peer.events, [opened(true, None), Event::Ready], "頼んでいなければ言わない");
}

/// 続けられなければ、わけを添えて新しく始める。
#[test]
fn a_conversation_that_is_gone_starts_anew() {
    let mut peer = greeted(again(true, Vec::new()), &["load"]);
    peer.update(said("agent_message_chunk"));
    peer.fail(json!({ "code": -32002, "message": "Not found" }));
    assert_eq!(peer.last()["method"], "session/new");
    assert_eq!(peer.last()["params"].get("sessionId"), None);
    // 前の会話のものが遅れて届いても、もう関わりが無い
    assert_eq!(peer.update(said("agent_message_chunk")), []);
    peer.reply(json!({ "sessionId": "s2" }));
    let holds = Some("Not found".into());
    assert_eq!(
        peer.events[1..],
        [Event::Opened { id: "s2".into(), remembers: false, holds, later: Later::ById }, Event::Ready]
    );
    // 続ける口が無いとき
    let mut peer = greeted(again(true, Vec::new()), &[]);
    peer.reply(json!({ "sessionId": "s2" }));
    assert!(peer.events.iter().any(|e| matches!(e, Event::Opened { remembers: false, holds: Some(_), .. })));
}

/// サインインが済んだら、同じ頼みをやり直す。
#[test]
fn signing_in_goes_back_to_the_same_request() {
    for (opening, can, method) in [
        (again(true, Vec::new()), &["load"][..], "session/load"),
        (again(false, Vec::new()), &["resume"][..], "session/resume"),
        (Opening::default(), &[][..], "session/new"),
    ] {
        let mut peer = greeted(opening, can);
        peer.fail(json!({ "code": -32000, "message": "Log in" }));
        assert!(matches!(peer.events.last(), Some(Event::SignIn { .. })));
        peer.tell(Order::SignIn("web".into()));
        peer.reply(json!({}));
        assert_eq!(peer.last()["method"], method);
    }
    // 断られて新しく始めるときも
    let mut peer = greeted(again(true, Vec::new()), &["load"]);
    peer.fail(json!({ "code": -32002, "message": "Not found" }));
    peer.fail(json!({ "code": -32000, "message": "Log in" }));
    peer.tell(Order::SignIn("web".into()));
    peer.reply(json!({}));
    assert_eq!(peer.last()["method"], "session/new");
    peer.reply(session());
    assert!(peer.events.contains(&opened(false, Some("Not found"))), "わけも残る");
}

/// 添えられる相手には添え、返事の値をそのまま使う。
#[test]
fn options_go_along_with_the_request() {
    let knobs = vec![knob("mode", Role::Mode, "b"), knob("model", Role::Model, "b")];
    let mut peer = greeted(again(false, knobs.clone()), &["resume", "options"]);
    let sent = json!([{ "configId": "mode", "value": "b" }, { "configId": "model", "value": "b" }]);
    assert_eq!(peer.last()["params"]["configOptions"], sent);
    peer.reply(json!({ "configOptions": options(&[("model", "b"), ("mode", "b")]) }));
    assert!(matches!(&peer.events[..], [Event::Knobs(_), e, Event::Ready] if *e == opened(true, None)));
    // もう無い設定のために断られたら、添えずに開く
    let mut peer = greeted(again(false, knobs.clone()), &["resume", "options"]);
    peer.fail(json!({ "code": -32602, "message": "Unknown option" }));
    assert_eq!(
        (&peer.last()["method"], peer.last()["params"].get("configOptions")),
        (&json!("session/resume"), None)
    );
    // 添えたものと関わりの無い誤りなら、2 度で諦める
    peer.fail(json!({ "code": -32602, "message": "Bad session" }));
    assert_eq!(peer.last()["method"], "session/new");
    let peer = greeted(again(false, knobs), &["resume"]);
    assert_eq!(peer.last()["params"].get("configOptions"), None, "名乗らない相手には送らない");
}

/// 名乗らない相手には、開いた後に 1 つずつ。モデルが先で、モードが最後。
#[test]
fn options_are_put_back_one_by_one() {
    let knobs = vec![
        knob("mode", Role::Mode, "b"),
        knob("effort", Role::Other, "b"),
        knob("model", Role::Model, "b"),
        knob("same", Role::Other, "a"),
    ];
    let mut peer = greeted(again(false, knobs), &["resume"]);
    let all = |values: [&str; 3]| {
        let [model, effort, mode] = values;
        json!({ "configOptions": options(&[("model", model), ("effort", effort), ("mode", mode), ("same", "a")]) })
    };
    peer.reply(all(["a", "a", "a"]));
    assert_eq!(peer.last()["params"], json!({ "sessionId": "s1", "configId": "model", "value": "b" }));
    assert!(!peer.events.contains(&Event::Ready), "戻すまで、依頼を受けない");
    peer.reply(all(["b", "a", "a"]));
    assert_eq!(peer.last()["params"]["configId"], "effort");
    // 変えたら、モードも変わった
    peer.reply(all(["b", "b", "b"]));
    assert_eq!(peer.last()["params"]["configId"], "effort", "もう同じなら頼まない");
    assert_eq!(peer.events[peer.events.len() - 2..], [opened(true, None), Event::Ready]);
}

/// 戻ったかは、今の値で決める。モードが違えば依頼を止め、ほかは断るだけ。
#[test]
fn what_cannot_be_put_back_is_told() {
    let lost = |knobs: Vec<Knob>, offered: Value| {
        let mut peer = greeted(again(false, knobs), &["resume"]);
        peer.reply(json!({ "configOptions": offered }));
        while !peer.events.contains(&Event::Ready) {
            peer.fail(json!({ "code": -32602, "message": "No" }));
        }
        peer.events.retain(|e| !matches!(e, Event::Knobs(_)));
        peer.events
    };
    let holds = |events: &[Event]| matches!(&events[0], Event::Opened { remembers: true, holds: Some(why), .. } if why.contains("mode was B"));
    let mode = || vec![knob("mode", Role::Mode, "b")];
    let refused = lost(mode(), options(&[("mode", "a")]));
    assert!(holds(&refused) && refused.len() == 2, "{refused:?}");
    let gone = lost(mode(), options(&[("model", "a")]));
    assert!(holds(&gone), "項目ごと無い: {gone:?}");
    let other = lost(vec![knob("model", Role::Model, "b")], options(&[("model", "a")]));
    assert!(
        matches!(&other[..], [Event::Opened { holds: None, .. }, Event::Failed(why), Event::Ready] if why.contains("model was B, and now is A")),
        "{other:?}"
    );
}

/// `modes` しか無い相手。返事に値が無いので、先に届いた知らせがあれば、それを正とする。
#[test]
fn the_mode_that_was_told_wins() {
    let modes = |now: &str| json!({ "modes": { "currentModeId": now, "availableModes": [{ "id": "a", "name": "A" }, { "id": "b", "name": "B" }] } });
    for (told, is_held) in [(None, false), (Some("b"), false), (Some("a"), true)] {
        // 選べる設定の名前は、相手が教えてきたもの
        let mut peer = greeted(Opening::default(), &[]);
        let mut first = modes("b");
        first["sessionId"] = json!("s1");
        peer.reply(first);
        let Event::Knobs(knobs) = peer.events[0].clone() else { panic!() };
        let mut peer = greeted(again(false, knobs), &["resume", "options"]);
        assert_eq!(peer.last()["params"].get("configOptions"), None, "設定の名前を持たない");
        peer.reply(modes("a"));
        assert_eq!(
            (&peer.last()["method"], &peer.last()["params"]["modeId"]),
            (&json!("session/set_mode"), &json!("b"))
        );
        let call = peer.last()["id"].clone();
        if let Some(told) = told {
            peer.update(json!({ "sessionUpdate": "current_mode_update", "currentModeId": told }));
        }
        peer.say(json!({ "jsonrpc": "2.0", "id": call, "result": {} }));
        let held = |e: &Event| matches!(e, Event::Opened { holds: Some(_), .. });
        assert_eq!(peer.events.iter().any(held), is_held, "{told:?}");
    }
}

/// 返事に設定が無ければ、途中で届いたものが今の設定。
#[test]
fn options_told_while_loading_are_kept() {
    let mut peer = greeted(again(true, vec![knob("mode", Role::Mode, "b")]), &["load"]);
    let told = json!({ "sessionUpdate": "config_option_update", "configOptions": options(&[("mode", "b")]) });
    peer.update(told);
    peer.reply(json!({}));
    assert_eq!(peer.events, [opened(true, None), Event::Ready]);
}

/// 新しい会話でも、選んであったモードを戻してから、依頼を受ける。
#[test]
fn a_new_conversation_gets_its_options_too() {
    let knobs = vec![knob("mode", Role::Mode, "b")];
    let mut peer = greeted(Opening::New { knobs }, &["options"]);
    assert_eq!(
        (&peer.last()["method"], peer.last()["params"].get("configOptions")),
        (&json!("session/new"), None)
    );
    peer.reply(json!({ "sessionId": "s1", "configOptions": options(&[("mode", "a")]) }));
    assert_eq!(peer.last()["params"], json!({ "sessionId": "s1", "configId": "mode", "value": "b" }));
    assert!(!peer.events.contains(&Event::Ready));
    peer.reply(json!({ "configOptions": options(&[("mode", "a")]) }));
    assert!(peer.events.iter().any(|e| matches!(e, Event::Opened { remembers: false, holds: Some(_), .. })));
}

/// 何も添えていないのに断られたら、同じ頼みを繰り返さない。
#[test]
fn a_request_without_options_is_not_repeated() {
    let mut peer = greeted(again(true, Vec::new()), &["load", "options"]);
    peer.fail(json!({ "code": -32602, "message": "Bad session" }));
    assert_eq!(peer.last()["method"], "session/new");
}
