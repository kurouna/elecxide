use agent::{AnswerKind, Change, Event, Order, Place, Role, StepState, ToolContent, ToolKind, ToolState};
use document::{Block, Content};
use proptest::prelude::*;
use serde_json::{Value, json};

use crate::{Peer, session};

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
    // コマンドが無ければ、説明は渡すものの中身。題 (`x`) と同じ文だけを省く
    let issue = read(json!({ "title": "Bug", "description": "Send the key" }));
    assert!(issue.1.is_some_and(|input| input.contains("Send the key")));
    assert_eq!(read(json!({ "description": "x" })), (None, None));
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
    let [Event::Knobs(knobs), Event::Opened { .. }, Event::Ready] = &peer.events[..] else {
        panic!("{:?}", peer.events)
    };
    let roles: Vec<_> = knobs.iter().map(|k| (&*k.id, k.role)).collect();
    let other = Role::Other;
    assert_eq!(
        roles,
        [("model", Role::Model), ("effort", other), ("ultracode", other), ("mode", Role::Mode)]
    );
}

/// ファイルなどへのリンクを Markdown にして、読み直したもの。
fn linked(name: &str, uri: &str) -> (String, Vec<(String, String)>) {
    let mut peer = Peer::working();
    let link = json!({ "type": "resource_link", "name": name, "uri": uri });
    let [Event::Said { text, .. }] =
        &peer.update(json!({ "sessionUpdate": "agent_message_chunk", "content": link }))[..]
    else {
        panic!()
    };
    let blocks = markdown::parse(format!("before {text} after")).blocks;
    let [Block { content: Content::Paragraph(rich), .. }] = &blocks[..] else { panic!("{text}: {blocks:?}") };
    let links = rich.links.iter().map(|(at, to)| (rich.text[at.clone()].to_owned(), to.clone()));
    (rich.text.clone(), links.collect())
}

#[test]
fn a_linked_resource_stays_one_link() {
    for (name, uri) in [
        ("a.rs", "file:///work/a.rs"),
        ("a](https://evil.example) [b", "file:///x"),
        ("a.rs", "file:///x> [b](<https://evil.example"),
        ("*a* `b` <i> &amp; \\", "file:///C:\\a b\\&amp;"),
        ("![x](y)", "https://example.com/?a=1&copy=2"),
    ] {
        assert_eq!(linked(name, uri), (format!("before {name} after"), vec![(name.into(), uri.into())]));
    }
    let (text, links) = linked("a\n\n# b", "file:///a\nb\r\t");
    assert_eq!(text, "before a # b after");
    assert_eq!(links, [("a # b".to_owned(), "file:///a%0Ab%0D%09".to_owned())]);
    assert_eq!(
        linked(" ", "file:///a").1,
        [("file:///a".to_owned(), "file:///a".to_owned())],
        "名前が無ければ行き先"
    );
}

proptest! {
    /// どんな名前と行き先でも、読み直すと同じ 1 つのリンクになる。
    #[test]
    fn any_linked_resource_comes_back(name in "[!-~あ-ん]{1,12}( [!-~]{1,6})?", uri in "[!-~]([ -~あ-ん]{0,20}[!-~])?") {
        prop_assert_eq!(linked(&name, &uri), (format!("before {name} after"), vec![(name, uri)]));
    }
}
