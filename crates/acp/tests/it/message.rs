use agent::{Driver, Event, Rest};
use proptest::prelude::*;
use serde_json::{Value, json};

use crate::{Peer, session};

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

/// 起こすときのプログラムが、標準出力に JSON の記録を書くことがある。返事や頼みごとと取り違えない。
#[test]
fn json_that_is_not_the_protocol_is_skipped() {
    let logs = [
        json!({ "id": 1, "level": "info" }),
        json!({ "id": 1, "result": { "protocolVersion": 9 } }),
        json!({ "id": 7, "method": "GET", "path": "/" }),
        json!({ "jsonrpc": "1.0", "id": 1, "result": null }),
        json!({ "jsonrpc": 2.0, "id": 1, "error": "x" }),
        json!({ "method": "session/update", "params": {} }),
    ];
    let mut peer = Peer::new();
    let before = peer.sent.len();
    logs.into_iter().for_each(|log| peer.say(log));
    assert_eq!((peer.sent.len(), &peer.gave_up, peer.events.len()), (before, &None, 0));
    peer.reply(json!({ "protocolVersion": 1 }));
    assert_eq!(peer.last()["method"], "session/new", "待っていた返事は、まだ受け取れる");
}

/// 番号は文字か数。ほかの形のものは、相手も突き合わせられない。
#[test]
fn a_request_needs_a_plain_id() {
    let mut peer = Peer::working();
    for id in [json!([1]), json!({ "n": 1 }), json!(true)] {
        peer.ask(id);
        assert_eq!((&peer.last()["id"], &peer.last()["error"]["code"]), (&Value::Null, &json!(-32600)));
    }
    assert_eq!((peer.sent.len(), peer.events.len()), (3, 0));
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
        "jsonrpc",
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
        for (id, json) in all.into_iter().enumerate() {
            peer.say(json.clone());
            peer.say(json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": json } }));
            let before = (peer.sent.len(), peer.events.len());
            peer.say(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": json }));
            prop_assert_eq!(peer.sent.len() + peer.events.len(), before.0 + before.1 + 1);
        }
    }
}

/// JavaScript の相手は、文字列を切ると、絵文字の半分を書く。頼みごとも返事も知らせも、失わない。
#[test]
fn half_an_emoji_loses_nothing() {
    for (written, read) in [
        (r"a\ud83d", "a\u{fffd}"),
        (r"\ude00b", "\u{fffd}b"),
        (r"\ud83d\ud83d\ude00", "\u{fffd}😀"),
        (r"\\ud83d \ud83d", "\\ud83d \u{fffd}"),
        (r"\ud83d語\n", "\u{fffd}語\n"),
    ] {
        let mut peer = Peer::working();
        let hear = |peer: &mut Peer, line: &str| {
            let acts = peer.client.hear(&line.replace("TEXT", written));
            peer.run(acts);
        };
        hear(
            &mut peer,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":
            {"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"TEXT"}}}}"#,
        );
        assert!(matches!(peer.events.pop(), Some(Event::Said { text, .. }) if text == read), "{written}");
        hear(
            &mut peer,
            r#"{"jsonrpc":"2.0","id":5,"method":"session/request_permission","params":{"sessionId":"s1",
            "toolCall":{"toolCallId":"t","title":"TEXT"},"options":[{"optionId":"y","name":"Y","kind":"allow_once"}]}}"#,
        );
        assert!(matches!(peer.events.pop(), Some(Event::Asked(_))), "{written}");
        hear(&mut peer, r#"{"jsonrpc":"2.0","id":3,"error":{"code":1,"message":"TEXT"}}"#);
        assert_eq!(peer.events.pop(), Some(Event::Rested(Rest::CutShort(read.into()))), "{written}");
    }
}

/// 読めないものが来たことは、伝える。返事だったかもしれない。関わりの無い記録は、言わない。
#[test]
fn what_cannot_be_read_is_told() {
    let mut peer = Peer::working();
    for broken in [r#"{"jsonrpc":"2.0","id":3,"result":"#, r#"{"jsonrpc":"2.0","id":3,"result":"\x"}"#] {
        let acts = peer.client.hear(broken);
        peer.run(acts);
        assert_eq!(
            peer.events.pop(),
            Some(Event::Failed("A message from the agent could not be read".into()))
        );
    }
    for other in ["{", "{ not json }", "see \"jsonrpc\""] {
        assert_eq!(peer.client.hear(other), [], "{other}");
    }
    // 初めの行に付くことのある印
    let acts =
        peer.client.hear("\u{feff}{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"stopReason\":\"end_turn\"}}");
    peer.run(acts);
    assert_eq!(peer.events, [Event::Rested(Rest::Finished)]);
}

/// 決まりと違う形でも、わけは見せる。
#[test]
fn a_reason_in_plain_text_is_shown() {
    let mut peer = Peer::new();
    peer.fail(json!("quota is used up"));
    assert_eq!(peer.gave_up.as_deref(), Some("quota is used up"));
}
