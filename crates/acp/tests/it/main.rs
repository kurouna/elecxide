//! 相手の言葉との行き来。仕様: <https://agentclientprotocol.com/protocol/v1/overview.md>

mod client;
mod historian;
mod message;
mod opening;
mod read;

use acp::Client;
use agent::{Act, Driver, Event, Opening, Order};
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
        Self::with(Opening::default())
    }

    fn with(opening: Opening) -> Self {
        let mut client = Client::new("/work", "elecxide", "0.1.0", opening);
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
                Act::Done => panic!("会話は、自分からは済まない"),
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

    /// 依頼を送り、仕事をしているもの。
    fn working() -> Self {
        let mut peer = Self::ready(session());
        peer.tell(Order::Say("x".into()));
        peer.sent.clear();
        peer
    }

    fn tell_nothing(&mut self, order: Order) {
        assert_eq!(self.client.tell(order), []);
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
