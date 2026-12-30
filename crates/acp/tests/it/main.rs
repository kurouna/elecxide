//! 相手の言葉との行き来。仕様: <https://agentclientprotocol.com/protocol/v1/overview.md>

use acp::Client;
use agent::{
    Act, Answer, AnswerKind, Change, Driver, Event, Order, Place, Rest, Role, Speaker, StepState,
    ToolContent, ToolKind, ToolState,
};
use proptest::prelude::*;
use serde_json::{Value, json};

struct Peer {
    client: Client,
    /// 送られてきたもの。
    sent: Vec<Value>,
    events: Vec<Event>,
    gave_up: Option<String>,
}

impl Peer {
    fn new() -> Self {
        let mut client = Client::new("/work", "gpuixzy", "0.1.0");
        let acts = client.begin();
        let mut peer = Self { client, sent: Vec::new(), events: Vec::new(), gave_up: None };
        peer.run(acts);
        peer
    }

    /// 話せる所まで進めたもの。
    fn ready(session: Value) -> Self {
        let mut peer = Self::new();
        peer.reply(json!({ "protocolVersion": 1, "agentCapabilities": {} }));
        peer.reply(session);
        peer.events.clear();
        peer.sent.clear();
        peer
    }

    fn run(&mut self, acts: Vec<Act>) {
        for act in acts {
            match act {
                Act::Write(line) => {
                    assert!(!line.contains('\n'), "1 行に 1 つ: {line}");
                    self.sent.push(serde_json::from_str(&line).expect("JSON"));
                }
                Act::Report(event) => self.events.push(event),
                Act::GiveUp(reason) => self.gave_up = Some(reason),
            }
        }
    }

    fn say(&mut self, message: Value) {
        let acts = self.client.hear(&message.to_string());
        self.run(acts);
    }

    fn last(&self) -> &Value {
        self.sent.last().expect("nothing was sent")
    }

    /// 最後に頼まれたことに返事をする。
    fn reply(&mut self, result: Value) {
        let id = self.last()["id"].clone();
        self.say(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    fn fail(&mut self, error: Value) {
        let id = self.last()["id"].clone();
        self.say(json!({ "jsonrpc": "2.0", "id": id, "error": error }));
    }

    fn update(&mut self, update: Value) -> Vec<Event> {
        self.events.clear();
        self.say(json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": update } }));
        std::mem::take(&mut self.events)
    }

    fn tell(&mut self, order: Order) -> &Value {
        let acts = self.client.tell(order);
        self.run(acts);
        self.last()
    }

    fn ask(&mut self, id: Value) {
        let options = json!([
            { "optionId": "yes", "name": "Allow", "kind": "allow_once" },
            { "optionId": "always", "name": "Always", "kind": "allow_always" },
            { "optionId": "no", "name": "Reject", "kind": "reject_once" },
        ]);
        let tool = json!({ "toolCallId": "t1", "title": "Run tests", "kind": "execute", "rawInput": { "command": "cargo test" } });
        self.say(json!({ "jsonrpc": "2.0", "id": id, "method": "session/request_permission",
            "params": { "sessionId": "s1", "toolCall": tool, "options": options } }));
    }
}

fn session() -> Value {
    json!({ "sessionId": "s1" })
}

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
    assert_eq!(peer.events, [Event::Knobs(Vec::new()), Event::Ready]);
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
    let Some(Event::SignIn(methods)) = peer.events.pop() else { panic!("{:?}", peer.events) };
    assert_eq!(
        methods.iter().map(|m| (&*m.id, &*m.about)).collect::<Vec<_>>(),
        [("browser", "Opens a browser")]
    );
    assert_eq!(peer.tell(Order::SignIn("browser".into()))["params"], json!({ "methodId": "browser" }));
    peer.fail(json!({ "code": 1, "message": "Closed" }));
    assert!(matches!(peer.events.pop(), Some(Event::SignIn(all)) if all == methods), "もう 1 度選べる");
    assert_eq!(peer.events.pop(), Some(Event::Failed("Closed".into())));
    peer.tell(Order::SignIn("browser".into()));
    peer.reply(json!({}));
    assert_eq!(peer.last()["method"], "session/new");
    // 端末の要る方法しか無い
    let mut peer = Peer::new();
    peer.reply(json!({ "protocolVersion": 1 }));
    peer.fail(json!({ "code": -32000, "message": "Authentication required" }));
    assert!(peer.gave_up.is_some_and(|r| r.contains("Sign in")));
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

#[test]
fn the_uses_of_tools_are_read() {
    let mut peer = Peer::ready(session());
    let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "title": "Edit a.rs", "kind": "edit", "status": "pending",
        "locations": [{ "path": "/work/a.rs", "line": 3 }, { "path": "/work/b.rs" }],
        "content": [
            { "type": "diff", "path": "/work/a.rs", "oldText": null, "newText": "x" },
            { "type": "content", "content": { "type": "text", "text": "ok" } },
            { "type": "terminal", "terminalId": "z" },
        ] });
    let [Event::Tool(tool)] = &peer.update(call)[..] else { panic!() };
    assert_eq!((tool.kind, tool.state), (Some(ToolKind::Edit), Some(ToolState::Waiting)));
    let place = |path: &str, line| Place { path: path.into(), line };
    assert_eq!(tool.places, Some(vec![place("/work/a.rs", Some(2)), place("/work/b.rs", None)]));
    let change = Change::new("/work/a.rs", None, "x");
    assert_eq!(tool.content, Some(vec![ToolContent::Change(change), ToolContent::Text("ok".into())]));
    let [Event::Tool(tool)] = &peer
        .update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "completed" }))[..]
    else {
        panic!()
    };
    assert_eq!(
        (tool.state, &tool.title, &tool.content),
        (Some(ToolState::Done), &None, &None),
        "書いていない所は前のまま"
    );
}

#[test]
fn the_plan_and_the_usage_are_read() {
    let mut peer = Peer::ready(session());
    let entries = json!([{ "content": "a", "status": "completed", "priority": "high" }, { "content": "b", "status": "in_progress" }, { "content": "c" }]);
    let [Event::Plan(plan)] = &peer.update(json!({ "sessionUpdate": "plan", "entries": entries }))[..] else {
        panic!()
    };
    assert_eq!(
        plan.iter().map(|s| s.state).collect::<Vec<_>>(),
        [StepState::Done, StepState::Running, StepState::Waiting]
    );
    assert_eq!(
        peer.update(json!({ "sessionUpdate": "usage_update", "used": 5, "size": 10 })),
        [Event::Usage { used: 5, size: 10 }]
    );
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

/// 頼まれたことには必ず返事をし、分からない知らせは読み飛ばす。
#[test]
fn unknown_things_do_not_stop_the_talk() {
    let mut peer = Peer::ready(session());
    peer.say(json!({ "jsonrpc": "2.0", "id": 3, "method": "fs/read_text_file", "params": { "path": "/etc/passwd" } }));
    assert_eq!((&peer.last()["id"], &peer.last()["error"]["code"]), (&json!(3), &json!(-32601)));
    assert_eq!(peer.update(json!({ "sessionUpdate": "later", "x": 1 })), []);
    let other = json!({ "sessionId": "s2", "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "x" } } });
    peer.say(json!({ "jsonrpc": "2.0", "method": "session/update", "params": other }));
    assert_eq!(peer.events, [], "ほかの会話のもの");
    let acts = ["npm warn deprecated", "", "[]", "3", "{}"].map(|line| peer.client.hear(line));
    assert!(acts.iter().all(Vec::is_empty));
}

/// 許可を求める道具に渡すものは、`command` のほかも、引数の区切りも、省かずに伝える。
#[test]
fn everything_passed_to_a_tool_is_read() {
    let mut peer = Peer::ready(session());
    let mut read = |input: Value| {
        let call =
            json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "title": "x", "rawInput": input });
        let [Event::Tool(tool)] = &peer.update(call)[..] else { panic!() };
        (tool.command.clone(), tool.input.clone())
    };
    let (command, input) = read(json!({ "command": ["rm", "a b", "", "日本"], "cwd": "/etc" }));
    assert_eq!(command.as_deref(), Some(r#"rm "a b" "" 日本"#));
    assert!(input.is_some_and(|input| input.contains("/etc") && !input.contains("rm")));
    assert_eq!(read(json!({ "command": "ls", "description": "List" })), (Some("ls".into()), None));
    assert!(read(json!({ "to": "someone" })).1.is_some_and(|input| input.contains("someone")));
    assert_eq!((read(json!({})), read(Value::Null)), ((None, None), (None, None)));
}

/// 意味の分からない答えを、断りとも許しとも読まない。
#[test]
fn an_unknown_kind_of_answer_stays_unknown() {
    let mut peer = Peer::ready(session());
    peer.tell(Order::Say("x".into()));
    let options =
        json!([{ "optionId": "a", "name": "A", "kind": "allow_forever" }, { "optionId": "b", "name": "B" }]);
    let params =
        json!({ "sessionId": session()["sessionId"], "toolCall": { "toolCallId": "t" }, "options": options });
    peer.say(json!({ "jsonrpc": "2.0", "id": 9, "method": "session/request_permission", "params": params }));
    let Some(Event::Asked(question)) = peer.events.pop() else { panic!("{:?}", peer.events) };
    assert_eq!(question.answers.iter().map(|a| a.kind).collect::<Vec<_>>(), [AnswerKind::Other; 2]);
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
        [Event::Rested(Rest::CutShort(_)), Event::SignIn(_)]
    ));
}

/// 本物の Claude のつなぎ役 (0.120.1) の返事から、形だけを写したもの。知らない欄と知らせがあっても、選べるものは分かる。
#[test]
fn the_reply_of_the_real_claude_adapter_is_read() {
    let option = |id: &str, category: &str, value: &str| {
        json!({ "id": id, "name": id, "description": "x", "category": category, "type": "select", "currentValue": value,
            "options": [{ "value": value, "name": value, "description": "y" }] })
    };
    let mut peer = Peer::new();
    peer.reply(json!({ "protocolVersion": 1, "authMethods": [], "agentCapabilities": { "_meta": { "authStatus": {} } } }));
    peer.say(json!({ "jsonrpc": "2.0", "method": "auth/status_update", "params": { "state": "authenticated", "accounts": [] } }));
    peer.reply(json!({ "sessionId": "s",
        "modes": { "currentModeId": "auto", "availableModes": [{ "id": "auto", "name": "Auto" }] },
        "configOptions": [option("model", "model", "opus"), option("effort", "thought_level", "default"),
            option("ultracode", "model_config", "off"), option("mode", "mode", "auto")] }));
    let [Event::Knobs(knobs), Event::Ready] = &peer.events[..] else { panic!("{:?}", peer.events) };
    let roles: Vec<_> = knobs.iter().map(|k| (&*k.id, k.role)).collect();
    let other = Role::Other;
    assert_eq!(
        roles,
        [("model", Role::Model), ("effort", other), ("ultracode", other), ("mode", Role::Mode)]
    );
}

fn any_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<u64>().prop_map(Value::from),
        prop::sample::select(vec!["s1", "text", "tool_call", "plan", "diff", "select", "content", "x"])
            .prop_map(Value::from),
    ];
    let keys = prop::sample::select(vec![
        "sessionId",
        "update",
        "sessionUpdate",
        "content",
        "type",
        "text",
        "toolCallId",
        "toolCall",
        "options",
        "optionId",
        "name",
        "configOptions",
        "id",
        "result",
        "error",
        "method",
        "params",
        "locations",
        "line",
        "path",
        "entries",
    ]);
    leaf.prop_recursive(5, 40, 6, move |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
            prop::collection::vec((keys.clone(), inner), 0..6)
                .prop_map(|pairs| Value::Object(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())),
        ]
    })
}

proptest! {
    /// どんなものが届いても落ちない。頼まれたことには、ちょうど 1 つ返すか、使う人に尋ねる。
    #[test]
    fn nothing_that_arrives_breaks_it(all in prop::collection::vec(any_json(), 1..8), method in prop::sample::select(vec!["session/update", "session/request_permission", "x"])) {
        let mut peer = Peer::ready(session());
        for json in all {
            peer.say(json.clone());
            peer.say(json!({ "method": "session/update", "params": { "sessionId": "s1", "update": json } }));
            let before = (peer.sent.len(), peer.events.len());
            peer.say(json!({ "id": 5, "method": method, "params": json }));
            prop_assert_eq!(peer.sent.len() + peer.events.len(), before.0 + before.1 + 1);
        }
    }
}
