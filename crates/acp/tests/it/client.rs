use agent::{Answer, AnswerKind, Event, Order, Rest, Speaker, ToolKind};
use serde_json::{Value, json};

use crate::{Peer, session};

#[test]
fn it_greets_then_opens_a_session() {
    let mut peer = Peer::new();
    let hello = peer.last();
    assert_eq!((&hello["jsonrpc"], &hello["method"]), (&json!("2.0"), &json!("initialize")));
    assert_eq!(hello["params"]["protocolVersion"], 1);
    let can = &hello["params"]["clientCapabilities"];
    assert_eq!(
        (&can["terminal"], &can["fs"]["writeTextFile"]),
        (&json!(false), &json!(false)),
        "自分で触ってもらう"
    );
    peer.reply(json!({ "protocolVersion": 1 }));
    assert_eq!(peer.last()["method"], "session/new");
    assert_eq!(peer.last()["params"], json!({ "cwd": "/work", "mcpServers": [] }));
    peer.reply(session());
    let opened = Event::Opened { id: "s1".into(), remembers: false, holds: None, later: agent::Later::Never };
    assert_eq!(peer.events, [Event::Knobs(Vec::new()), opened, Event::Ready]);
}

#[test]
fn another_version_or_a_failure_ends_the_talk() {
    let mut peer = Peer::new();
    peer.reply(json!({ "protocolVersion": 2 }));
    assert!(peer.gave_up.as_ref().is_some_and(|r| r.contains("(2)")), "{:?}", peer.gave_up);
    let mut peer = Peer::new();
    peer.reply(json!({ "protocolVersion": 1 }));
    peer.fail(json!({ "code": -32603, "message": "Internal error", "data": { "details": "no model" } }));
    assert_eq!(peer.gave_up.as_deref(), Some("Internal error: no model"));
}

#[test]
fn signing_in_comes_before_the_session() {
    let mut peer = Peer::new();
    let methods = json!([
        { "id": "browser", "name": "Log in", "description": "Opens a browser" },
        { "id": "tty", "name": "Terminal", "type": "terminal" },
    ]);
    peer.reply(json!({ "protocolVersion": 1, "authMethods": methods }));
    peer.fail(json!({ "code": -32000, "message": "Authentication required" }));
    let Some(Event::SignIn { methods, .. }) = peer.events.pop() else { panic!("{:?}", peer.events) };
    assert_eq!(
        methods.iter().map(|m| (&*m.id, &*m.about)).collect::<Vec<_>>(),
        [("browser", "Opens a browser")]
    );
    assert_eq!(peer.tell(Order::SignIn("browser".into()))["params"], json!({ "methodId": "browser" }));
    peer.fail(json!({ "code": 1, "message": "Closed" }));
    assert!(
        matches!(&peer.events[..], [Event::SignIn { methods: all, reason }] if *all == methods && reason == "Closed"),
        "わけと一緒に、もう 1 度選べる"
    );
    peer.events.clear();
    peer.tell(Order::SignIn("browser".into()));
    peer.reply(json!({}));
    assert_eq!(peer.last()["method"], "session/new");
    // 端末の要る方法しか無い
    let mut peer = Peer::new();
    peer.reply(json!({ "protocolVersion": 1 }));
    peer.fail(json!({ "code": -32000, "message": "Run `foo login` first" }));
    // 何をすればよいかを知っているのは、断った相手だけのことがある
    let told = Event::SignIn { methods: Vec::new(), reason: "Run `foo login` first".into() };
    assert_eq!((peer.events.last(), &peer.gave_up), (Some(&told), &None));
    // 会話の途中で切れたとき
    let mut peer = Peer::ready(session());
    peer.tell(Order::Say("x".into()));
    peer.fail(json!({ "code": -32000, "message": "Expired" }));
    assert!(matches!(
        &peer.events[peer.events.len() - 2..],
        [Event::Rested(Rest::CutShort(_)), Event::SignIn { methods: none, .. }] if none.is_empty()
    ));
}

/// ほかの PC のバッチファイルを通すこともあるので、端末を使う方法は、できると名乗らない。
#[test]
fn signing_in_through_a_terminal_is_not_offered() {
    let peer = Peer::new();
    assert_eq!(peer.last()["params"]["clientCapabilities"].get("auth"), None);
}

#[test]
fn a_turn_ends_with_its_reply() {
    let mut peer = Peer::ready(session());
    let prompt = peer.tell(Order::Say("やあ\n2".into()));
    assert_eq!(
        prompt["params"],
        json!({ "sessionId": "s1", "prompt": [{ "type": "text", "text": "やあ\n2" }] })
    );
    let said = json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m", "content": { "type": "text", "text": "Hi" } });
    let expected = Event::Said { who: Speaker::Agent, message: Some("m".into()), text: "Hi".into() };
    assert_eq!(peer.update(said), [expected]);
    for (reason, rest) in
        [("end_turn", Rest::Finished), ("cancelled", Rest::Stopped), ("future", Rest::Finished)]
    {
        peer.tell(Order::Say("x".into()));
        peer.reply(json!({ "stopReason": reason }));
        assert_eq!(peer.events.pop(), Some(Event::Rested(rest)));
    }
    for reason in ["max_tokens", "max_turn_requests", "refusal"] {
        peer.tell(Order::Say("x".into()));
        peer.reply(json!({ "stopReason": reason }));
        assert!(matches!(peer.events.pop(), Some(Event::Rested(Rest::CutShort(_)))));
    }
    peer.tell(Order::Say("x".into()));
    peer.fail(json!({ "code": -32603, "message": "Overloaded" }));
    assert_eq!(peer.events.pop(), Some(Event::Rested(Rest::CutShort("Overloaded".into()))));
}

#[test]
fn the_answer_goes_back_under_the_agents_own_number() {
    for id in [json!(7), json!("a-7")] {
        let mut peer = Peer::ready(session());
        peer.tell(Order::Say("x".into()));
        peer.ask(id.clone());
        let Some(Event::Asked(question)) = peer.events.pop() else { panic!("{:?}", peer.events) };
        assert_eq!(
            (question.tool.kind, question.tool.command.as_deref()),
            (Some(ToolKind::Run), Some("cargo test"))
        );
        let kinds = |a: &Answer| a.kind;
        assert_eq!(
            question.answers.iter().map(kinds).collect::<Vec<_>>(),
            [AnswerKind::AllowOnce, AnswerKind::AllowAlways, AnswerKind::RejectOnce]
        );
        let reply = peer.tell(Order::Answer { question: question.id, answer: "yes".into() }).clone();
        assert_eq!(
            (&reply["id"], &reply["result"]["outcome"]),
            (&id, &json!({ "outcome": "selected", "optionId": "yes" }))
        );
        // 2 度は答えない
        let count = peer.sent.len();
        peer.tell(Order::Answer { question: question.id, answer: "no".into() });
        assert_eq!(peer.sent.len(), count);
    }
}

#[test]
fn stopping_cancels_the_open_questions() {
    let mut peer = Peer::ready(session());
    peer.tell(Order::Say("x".into()));
    peer.ask(json!(7));
    let turn = peer.sent[0]["id"].clone();
    peer.sent.clear();
    peer.tell(Order::Stop);
    assert_eq!(
        peer.sent[0],
        json!({ "jsonrpc": "2.0", "id": 7, "result": { "outcome": { "outcome": "cancelled" } } })
    );
    assert_eq!(
        peer.sent[1],
        json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": "s1" } })
    );
    // やめている間に来た問いも
    peer.ask(json!(8));
    assert_eq!(
        (&peer.last()["id"], &peer.last()["result"]["outcome"]["outcome"]),
        (&json!(8), &json!("cancelled"))
    );
    peer.say(json!({ "jsonrpc": "2.0", "id": turn, "error": { "code": -32800, "message": "aborted" } }));
    assert_eq!(peer.events.pop(), Some(Event::Rested(Rest::Stopped)), "誤りとして返す相手もいる");
    peer.tell(Order::Say("y".into()));
    peer.ask(json!(9));
    assert!(matches!(peer.events.pop(), Some(Event::Asked(_))), "次の依頼では、また尋ねる");
}

#[test]
fn a_question_can_be_withdrawn() {
    let mut peer = Peer::ready(session());
    peer.tell(Order::Say("x".into()));
    peer.ask(json!("q"));
    let Some(Event::Asked(question)) = peer.events.pop() else { panic!() };
    peer.say(json!({ "jsonrpc": "2.0", "method": "$/cancel_request", "params": { "requestId": "q" } }));
    assert_eq!((&peer.last()["id"], &peer.last()["error"]["code"]), (&json!("q"), &json!(-32800)));
    assert_eq!(peer.events.pop(), Some(Event::Withdrawn(question.id)));
}

/// モデルの違いは、名前と選べる値としてだけ見える。
#[test]
fn models_and_modes_are_knobs() {
    let options = json!([
        { "id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "a",
          "options": [{ "value": "a", "name": "A" }, { "group": "g", "name": "G", "options": [{ "value": "b", "name": "B", "description": "big" }] }] },
        { "id": "future", "type": "slider", "currentValue": 3 },
    ]);
    let mut peer = Peer::new();
    peer.reply(json!({ "protocolVersion": 1 }));
    peer.reply(json!({ "sessionId": "s1", "configOptions": options, "modes": { "currentModeId": "x", "availableModes": [] } }));
    let Event::Knobs(knobs) = &peer.events[0] else { panic!() };
    assert_eq!((knobs.len(), knobs[0].shown(), &*knobs[0].choices[1].about), (1, "A", "big"));
    let order = Order::Turn { knob: "model".into(), value: "b".into() };
    assert_eq!(peer.tell(order)["params"], json!({ "sessionId": "s1", "configId": "model", "value": "b" }));
    peer.reply(json!({ "configOptions": [{ "id": "model", "name": "Model", "type": "select", "currentValue": "b", "options": [] }] }));
    assert!(matches!(peer.events.last(), Some(Event::Knobs(k)) if k[0].value == "b"));
}

#[test]
fn older_agents_have_modes() {
    let modes = json!({ "currentModeId": "ask", "availableModes": [{ "id": "ask", "name": "Ask" }, { "id": "code", "name": "Code" }] });
    let mut peer = Peer::new();
    peer.reply(json!({ "protocolVersion": 1 }));
    peer.reply(json!({ "sessionId": "s1", "modes": modes }));
    let Event::Knobs(knobs) = peer.events[0].clone() else { panic!() };
    assert_eq!((&*knobs[0].name, knobs[0].shown()), ("Mode", "Ask"));
    let order = Order::Turn { knob: knobs[0].id.clone(), value: "code".into() };
    assert_eq!(peer.tell(order)["params"], json!({ "sessionId": "s1", "modeId": "code" }));
    peer.reply(Value::Null);
    assert!(matches!(peer.events.last(), Some(Event::Knobs(k)) if k[0].shown() == "Code"));
    let [Event::Knobs(k)] =
        &peer.update(json!({ "sessionUpdate": "current_mode_update", "currentModeId": "ask" }))[..]
    else {
        panic!()
    };
    assert_eq!(k[0].shown(), "Ask");
}

#[test]
fn a_sign_in_that_runs_out_is_asked_for_again() {
    let mut peer = Peer::new();
    peer.reply(json!({ "protocolVersion": 1, "authMethods": [{ "id": "web", "name": "Log in" }] }));
    peer.reply(session());
    peer.tell(Order::Say("x".into()));
    peer.fail(json!({ "code": -32000, "message": "Expired" }));
    assert!(matches!(
        &peer.events[peer.events.len() - 2..],
        [Event::Rested(Rest::CutShort(_)), Event::SignIn { .. }]
    ));
    // 同じ会話の続きから話す
    peer.tell(Order::SignIn("web".into()));
    peer.reply(json!({}));
    assert_eq!(
        (peer.last()["method"].as_str(), peer.events.last()),
        (Some("authenticate"), Some(&Event::Ready))
    );
    assert_eq!(peer.tell(Order::Say("x".into()))["params"]["sessionId"], "s1");
}

/// 読めない頼みごとも、ほかの会話のものも、使う人には見せずに断る。
#[test]
fn a_question_that_cannot_be_shown_is_refused() {
    let mut peer = Peer::working();
    let tool = json!({ "toolCallId": "t" });
    let options = json!([{ "optionId": "a", "name": "A", "kind": "allow_once" }]);
    let ask = |peer: &mut Peer, params: Value| {
        peer.say(
            json!({ "jsonrpc": "2.0", "id": 9, "method": "session/request_permission", "params": params }),
        );
        peer.last().clone()
    };
    for params in [
        Value::Null,
        json!([]),
        json!({ "sessionId": "s1", "options": options }),
        json!({ "sessionId": "s1", "toolCall": tool }),
        json!({ "sessionId": "s1", "toolCall": tool, "options": [] }),
        json!({ "sessionId": "s1", "toolCall": tool, "options": [{ "name": "no id" }] }),
        json!({ "sessionId": "s1", "toolCall": {}, "options": options }),
    ] {
        let reply = ask(&mut peer, params);
        assert_eq!((&reply["id"], &reply["error"]["code"]), (&json!(9), &json!(-32602)));
    }
    let reply = ask(&mut peer, json!({ "sessionId": "s2", "toolCall": tool, "options": options }));
    assert_eq!(reply["result"]["outcome"]["outcome"], "cancelled");
    assert_eq!((peer.sent.len(), peer.events.len()), (8, 0));
}

#[test]
fn only_an_open_question_can_be_withdrawn() {
    let mut peer = Peer::working();
    let withdraw = |peer: &mut Peer, id: Value| {
        peer.events.clear();
        peer.sent.clear();
        peer.say(json!({ "jsonrpc": "2.0", "method": "$/cancel_request", "params": { "requestId": id } }));
        (peer.sent.len(), peer.events.len())
    };
    peer.ask(json!(7));
    // `7` と `"7"` は違う番号
    for id in [json!(8), json!("7"), json!([7]), Value::Null] {
        assert_eq!(withdraw(&mut peer, id), (0, 0));
    }
    assert_eq!(withdraw(&mut peer, json!(7)), (1, 1));
    assert_eq!(withdraw(&mut peer, json!(7)), (0, 0), "2 度目");
}

/// 同じ番号で尋ね直したら、相手が待っている答えは 1 つ。前の問いは見せておかない。
#[test]
fn asking_again_under_the_same_id_replaces_the_question() {
    let mut peer = Peer::working();
    peer.ask(json!(7));
    peer.ask(json!(7));
    let [Event::Asked(first), Event::Withdrawn(gone), Event::Asked(second)] = &peer.events[..] else {
        panic!("{:?}", peer.events)
    };
    assert_eq!(first.id, *gone);
    let (first, second) = (first.id, second.id);
    peer.tell_nothing(Order::Answer { question: first, answer: "yes".into() });
    assert_eq!(peer.tell(Order::Answer { question: second, answer: "no".into() })["id"], 7);
    assert_eq!(peer.sent.len(), 1);
    // 断る頼みごとでも、その番号への返事はもう済んだことになる
    peer.ask(json!(8));
    peer.events.clear();
    peer.say(json!({ "jsonrpc": "2.0", "id": 8, "method": "later" }));
    assert!(matches!(peer.events[..], [Event::Withdrawn(_)]), "{:?}", peer.events);
}

/// 答えを待つ問いを、限りなく溜めない。
#[test]
fn too_many_questions_are_refused() {
    let mut peer = Peer::working();
    (0..1000).for_each(|id| peer.ask(json!(id)));
    let (asked, refused) = (peer.events.len(), peer.sent.len());
    assert!((10..500).contains(&asked) && asked + refused == 1000, "{asked} {refused}");
    assert_eq!(peer.last()["error"]["message"], "Too many questions");
    let Event::Asked(first) = peer.events[0].clone() else { panic!() };
    peer.tell(Order::Answer { question: first.id, answer: "yes".into() });
    peer.ask(json!("next"));
    assert_eq!(peer.events.len(), asked + 1, "1 つ答えれば、また 1 つ尋ねられる");
}

/// 答えを待たずに番が終わったら、その問いは取り消したと返す。返さないと、相手の側に残り続ける。
#[test]
fn a_question_left_when_the_turn_ends_is_cancelled() {
    let mut peer = Peer::ready(session());
    peer.tell(Order::Say("x".into()));
    let turn = peer.last()["id"].clone();
    peer.ask(json!(7));
    peer.say(json!({ "jsonrpc": "2.0", "id": turn, "result": { "stopReason": "end_turn" } }));
    assert_eq!(
        (&peer.last()["id"], &peer.last()["result"]["outcome"]["outcome"]),
        (&json!(7), &json!("cancelled"))
    );
}

/// 使わない口は、使えないと名乗る。ファイルに触るのは、エージェントの側だけ。
#[test]
fn no_files_and_no_terminal_are_offered() {
    let peer = Peer::new();
    let can = &peer.sent[0]["params"]["clientCapabilities"];
    assert_eq!(can, &json!({ "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false }));
}
