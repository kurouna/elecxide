//! 過去の会話の一覧。

use acp::Historian;
use agent::{Act, Driver, Event, Order, Past};
use serde_json::{Value, json};

struct Asked {
    historian: Historian,
    sent: Vec<Value>,
    events: Vec<Event>,
    /// 済んだか、できなかったわけ。
    end: Option<Result<(), String>>,
}

impl Asked {
    fn new() -> Self {
        let mut historian = Historian::new("/work", "elecxide", "0.1.0");
        let acts = historian.begin();
        let mut asked = Self { historian, sent: Vec::new(), events: Vec::new(), end: None };
        asked.run(acts);
        asked
    }

    fn listing() -> Self {
        let mut asked = Self::new();
        asked.answer(
            "result",
            json!({ "protocolVersion": 1, "agentCapabilities": { "sessionCapabilities": { "list": {} } } }),
        );
        asked
    }

    fn run(&mut self, acts: Vec<Act>) {
        for act in acts {
            assert_eq!(self.end, None, "済んだ後は、何もしない");
            match act {
                Act::Write(line) => self.sent.push(serde_json::from_str(&line).expect("JSON")),
                Act::Report(event) => self.events.push(event),
                Act::GiveUp(reason) => self.end = Some(Err(reason)),
                Act::Done => self.end = Some(Ok(())),
            }
        }
    }

    fn say(&mut self, message: Value) {
        let acts = self.historian.hear(&message.to_string());
        self.run(acts);
    }

    fn answer(&mut self, key: &str, value: Value) {
        let id = self.sent.last().expect("nothing was sent")["id"].clone();
        self.say(json!({ "jsonrpc": "2.0", "id": id, key: value }));
    }

    fn last(&self) -> &Value {
        self.sent.last().expect("nothing was sent")
    }
}

#[test]
fn it_lists_the_conversations_of_the_folder() {
    let mut asked = Asked::listing();
    assert_eq!(
        (&asked.last()["method"], &asked.last()["params"]),
        (&json!("session/list"), &json!({ "cwd": "/work" }))
    );
    asked.answer(
        "result",
        json!({ "sessions": [
        { "sessionId": "a", "cwd": "/work", "title": "Fix it", "updatedAt": "2027-01-02T03:04:05Z" },
        { "sessionId": "b", "cwd": "/work", "title": null, "updatedAt": null },
        { "cwd": "/work" },
        "junk",
    ] }),
    );
    let past = |id: &str, title: &str, updated: Option<&str>| Past {
        id: id.into(),
        dir: "/work".into(),
        title: title.into(),
        updated: updated.map(str::to_owned),
    };
    let found = vec![past("a", "Fix it", Some("2027-01-02T03:04:05Z")), past("b", "", None)];
    assert_eq!(asked.events, [Event::Past { found, is_cut: false }]);
    assert_eq!(asked.end, Some(Ok(())));
    assert!(asked.sent.iter().all(|sent| sent["method"] != "session/new"), "会話は始めない");
}

/// 1 ページを取ってからフォルダで絞る相手では、0 件で、続きのあるページがある。
#[test]
fn an_empty_page_is_not_the_end() {
    let mut asked = Asked::listing();
    asked.answer("result", json!({ "sessions": [], "nextCursor": "2" }));
    assert_eq!(asked.last()["params"], json!({ "cwd": "/work", "cursor": "2" }));
    asked.answer("result", json!({ "sessions": [{ "sessionId": "a", "cwd": "/work" }], "nextCursor": null }));
    assert_eq!((asked.events.len(), asked.end), (2, Some(Ok(()))));
}

#[test]
fn it_ends_even_when_the_pages_do_not() {
    let mut asked = Asked::listing();
    for _ in 0..1000 {
        if asked.end.is_some() {
            break;
        }
        asked.answer("result", json!({ "sessions": [], "nextCursor": "again" }));
    }
    assert_eq!(asked.end, Some(Ok(())));
    assert_eq!(asked.events.len(), 100);
    assert!(matches!(asked.events.last(), Some(Event::Past { is_cut: true, .. })));
}

#[test]
fn what_cannot_be_listed_is_told() {
    let mut asked = Asked::new();
    asked.answer("result", json!({ "protocolVersion": 1, "agentCapabilities": { "loadSession": true } }));
    assert_eq!(asked.end, Some(Err("The agent cannot list past conversations".into())));
    let mut asked = Asked::new();
    asked.answer("result", json!({ "protocolVersion": 9 }));
    assert!(asked.end.is_some_and(|end| end.is_err_and(|why| why.contains("(9)"))));
    let mut asked = Asked::listing();
    asked.answer("error", json!({ "code": -32603, "message": "Broken" }));
    assert_eq!(asked.end, Some(Err("Broken".into())));
    let mut asked = Asked::listing();
    asked.answer("error", json!({ "code": -32000, "message": "Log in" }));
    assert!(matches!(&asked.events[..], [Event::SignIn { reason, .. }] if reason == "Log in"));
    assert_eq!(asked.end, Some(Ok(())));
}

/// 尋ねている間に頼まれたことは断る。知らせと、頼んでいない返事は読み飛ばす。
#[test]
fn it_does_nothing_else() {
    let mut asked = Asked::listing();
    let listing = asked.last().clone();
    asked.say(json!({ "jsonrpc": "2.0", "id": "x", "method": "session/request_permission", "params": {} }));
    assert_eq!((&asked.last()["id"], &asked.last()["error"]["code"]), (&json!("x"), &json!(-32601)));
    asked.say(json!({ "jsonrpc": "2.0", "method": "session/update", "params": {} }));
    asked.say(json!({ "jsonrpc": "2.0", "id": 99, "result": {} }));
    assert_eq!(asked.historian.tell(Order::Stop), []);
    assert_eq!((asked.events.len(), &asked.end), (0, &None));
    asked.say(json!({ "jsonrpc": "2.0", "id": listing["id"], "result": { "sessions": [] } }));
    assert_eq!(asked.end, Some(Ok(())));
}

#[test]
fn a_list_that_cannot_be_read_is_told() {
    let mut asked = Asked::listing();
    let acts = asked.historian.hear(r#"{"jsonrpc":"2.0","id":1,"result":"#);
    assert_eq!(acts, [Act::GiveUp("A message from the agent could not be read".into())]);
}
