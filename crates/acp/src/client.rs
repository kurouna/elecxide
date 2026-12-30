//! 話の進め方。何を頼んでいて、どの返事を待っているかを持つ。

use std::collections::BTreeMap;

use agent::{Act, Choice, Driver, Event, Knob, Order, Question, Rest};
use serde_json::{Value, json};

use crate::read;

const VERSION: u64 = 1;

/// 使う前にサインインが要る、という誤り。
const AUTH_REQUIRED: i64 = -32000;
const NO_SUCH_METHOD: i64 = -32601;
const BAD_PARAMS: i64 = -32602;
const CANCELLED: i64 = -32800;

/// `modes` を、ほかの設定と同じ形で見せるときの名前。`configOptions` のものとは重ならない。
const MODES: &str = "\u{0}modes";

/// 返事を待っている頼みごと。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Initialize,
    Open,
    SignIn,
    Say,
    Turn,
    Mode(String),
}

#[derive(Debug)]
pub struct Client {
    /// 仕事をするフォルダ。
    dir: String,
    /// 自分の名前と版。
    name: &'static str,
    version: &'static str,
    last: u64,
    calls: BTreeMap<u64, Call>,
    session: Option<String>,
    methods: Vec<Choice>,
    knobs: Vec<Knob>,
    /// 答えを待っている相手の頼みごとの番号。相手の付けた番号は、文字のこともある。
    questions: BTreeMap<u64, Value>,
    is_stopping: bool,
}

impl Client {
    pub fn new(dir: impl Into<String>, name: &'static str, version: &'static str) -> Self {
        Self {
            dir: dir.into(),
            name,
            version,
            last: 0,
            calls: BTreeMap::new(),
            session: None,
            methods: Vec::new(),
            knobs: Vec::new(),
            questions: BTreeMap::new(),
            is_stopping: false,
        }
    }

    fn call(&mut self, call: Call, method: &str, params: Value) -> Act {
        self.last += 1;
        self.calls.insert(self.last, call);
        write(json!({ "jsonrpc": "2.0", "id": self.last, "method": method, "params": params }))
    }

    fn open(&mut self) -> Act {
        self.call(Call::Open, "session/new", json!({ "cwd": self.dir, "mcpServers": [] }))
    }

    /// 相手からの頼みごと。必ず返事をする。しないと、相手は待ち続ける。
    fn asked(&mut self, id: &Value, method: &str, params: &Value) -> Vec<Act> {
        if method != "session/request_permission" {
            return vec![refuse(id, NO_SUCH_METHOD, "Method not found")];
        }
        let answers = read::answers(params);
        let Some(tool) = params.get("toolCall").and_then(read::tool).filter(|_| !answers.is_empty()) else {
            return vec![refuse(id, BAD_PARAMS, "Invalid params")];
        };
        if self.is_stopping || !self.is_mine(params) {
            return vec![cancelled(id)];
        }
        self.last += 1;
        self.questions.insert(self.last, id.clone());
        vec![Act::Report(Event::Asked(Question { id: self.last, tool, answers }))]
    }

    fn is_mine(&self, params: &Value) -> bool {
        self.session.is_some() && read::text(params, "sessionId") == self.session
    }

    /// 相手が頼みごとを取り下げた。それにも返事が要る。
    fn withdrawn(&mut self, params: &Value) -> Vec<Act> {
        let id = params.get("requestId");
        let Some(question) = self.questions.iter().find(|(_, q)| Some(*q) == id).map(|(n, _)| *n) else {
            return Vec::new();
        };
        let id = self.questions.remove(&question);
        let reply = id.map(|id| refuse(&id, CANCELLED, "Request cancelled"));
        reply.into_iter().chain([Act::Report(Event::Withdrawn(question))]).collect()
    }

    fn told(&mut self, method: &str, params: &Value) -> Vec<Act> {
        if method == "$/cancel_request" {
            return self.withdrawn(params);
        }
        if method != "session/update" || !self.is_mine(params) {
            return Vec::new();
        }
        let Some(update) = params.get("update") else { return Vec::new() };
        if update.get("sessionUpdate").is_some_and(|kind| kind == "current_mode_update") {
            let mode = read::text(update, "currentModeId");
            return mode.map(|mode| self.turned(MODES, mode)).into_iter().collect();
        }
        match read::update(update) {
            Some(Event::Knobs(knobs)) => vec![self.set_knobs(knobs)],
            event => event.map(Act::Report).into_iter().collect(),
        }
    }

    fn set_knobs(&mut self, knobs: Vec<Knob>) -> Act {
        self.knobs = knobs;
        Act::Report(Event::Knobs(self.knobs.clone()))
    }

    fn turned(&mut self, id: &str, value: String) -> Act {
        self.knobs.iter_mut().filter(|knob| knob.id == id).for_each(|knob| knob.value.clone_from(&value));
        Act::Report(Event::Knobs(self.knobs.clone()))
    }

    fn answered(&mut self, call: Call, result: Result<&Value, &Value>) -> Vec<Act> {
        match (call, result) {
            (Call::Initialize, Ok(result)) => {
                let version = result.get("protocolVersion").and_then(Value::as_u64);
                if version != Some(VERSION) {
                    let version = version.map_or("unknown".into(), |v| v.to_string());
                    return vec![Act::GiveUp(format!("The agent speaks another version of ACP ({version})"))];
                }
                self.methods = read::methods(result);
                vec![self.open()]
            }
            (Call::Open, Ok(result)) => {
                self.session = read::text(result, "sessionId");
                if self.session.is_none() {
                    return vec![Act::GiveUp("The agent did not start a session".into())];
                }
                let mut knobs = read::knobs(result);
                if knobs.is_empty() {
                    knobs.extend(read::modes(result, MODES));
                }
                vec![self.set_knobs(knobs), Act::Report(Event::Ready)]
            }
            (Call::Open, Err(error)) if needs_sign_in(error) => match self.sign_in() {
                Some(sign_in) => vec![sign_in],
                None => vec![Act::GiveUp(format!(
                    "Sign in with the agent's own command first: {}",
                    read::reason(error)
                ))],
            },
            (Call::Initialize | Call::Open, Err(error)) => vec![Act::GiveUp(read::reason(error))],
            (Call::SignIn, Ok(_)) => vec![self.open()],
            // もう 1 度、方法を選べる
            (Call::SignIn, Err(error)) => failed(error).into_iter().chain(self.sign_in()).collect(),
            (Call::Say, result) => {
                let was_stopping = std::mem::take(&mut self.is_stopping);
                let rest = match result {
                    Ok(result) => read::rest(result),
                    // やめたことを、誤りとして返す相手もいる
                    Err(_) if was_stopping => Rest::Stopped,
                    Err(error) => Rest::CutShort(read::reason(error)),
                };
                // 答えを待たずに終えた
                let mut acts = self.drop_questions();
                acts.push(Act::Report(Event::Rested(rest)));
                // 途中で、サインインの期限が切れることもある
                acts.extend(result.err().filter(|e| needs_sign_in(e)).and_then(|_| self.sign_in()));
                acts
            }
            (Call::Turn, Ok(result)) if result.get("configOptions").is_some() => {
                vec![self.set_knobs(read::knobs(result))]
            }
            (Call::Turn, Ok(_)) => Vec::new(),
            (Call::Mode(mode), Ok(_)) => vec![self.turned(MODES, mode)],
            (Call::Turn | Call::Mode(_), Err(error)) => failed(error),
        }
    }

    /// サインインの方法を選んでもらう。こちらでできる方法が無ければ `None`。
    fn sign_in(&self) -> Option<Act> {
        (!self.methods.is_empty()).then(|| Act::Report(Event::SignIn(self.methods.clone())))
    }

    fn drop_questions(&mut self) -> Vec<Act> {
        std::mem::take(&mut self.questions).values().map(cancelled).collect()
    }
}

impl Driver for Client {
    fn begin(&mut self) -> Vec<Act> {
        // ファイルと端末は、エージェントが自分で触る。こちらの口を使わせると、使わない相手との 2 通りになる
        let about = json!({
            "protocolVersion": VERSION,
            "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
            "clientInfo": { "name": self.name, "title": self.name, "version": self.version },
        });
        vec![self.call(Call::Initialize, "initialize", about)]
    }

    fn hear(&mut self, line: &str) -> Vec<Act> {
        // 起こすときのプログラムが、JSON でないものを書くことがある
        let Ok(Value::Object(message)) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        let id = message.get("id").filter(|id| !id.is_null());
        let params = message.get("params").unwrap_or(&Value::Null);
        match (message.get("method").and_then(Value::as_str), id) {
            (Some(method), Some(id)) => self.asked(id, method, params),
            (Some(method), None) => self.told(method, params),
            (None, id) => {
                let call = id.and_then(Value::as_u64).and_then(|id| self.calls.remove(&id));
                let result = match (message.get("error"), message.get("result")) {
                    (Some(error), _) if !error.is_null() => Err(error),
                    (_, result) => Ok(result.unwrap_or(&Value::Null)),
                };
                call.map(|call| self.answered(call, result)).unwrap_or_default()
            }
        }
    }

    fn tell(&mut self, order: Order) -> Vec<Act> {
        if let Order::SignIn(method) = order {
            return vec![self.call(Call::SignIn, "authenticate", json!({ "methodId": method }))];
        }
        let Some(session) = self.session.clone() else {
            return vec![Act::Report(Event::Failed("The agent is not ready yet".into()))];
        };
        match order {
            Order::Say(text) => {
                self.is_stopping = false;
                let prompt = json!([{ "type": "text", "text": text }]);
                vec![self.call(
                    Call::Say,
                    "session/prompt",
                    json!({ "sessionId": session, "prompt": prompt }),
                )]
            }
            Order::Stop => {
                self.is_stopping = self.calls.values().any(|call| *call == Call::Say);
                let mut acts = self.drop_questions();
                let params = json!({ "sessionId": session });
                acts.push(write(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": params })));
                acts
            }
            Order::Answer { question, answer } => {
                let Some(id) = self.questions.remove(&question) else { return Vec::new() };
                let outcome = json!({ "outcome": "selected", "optionId": answer });
                vec![reply(&id, json!({ "outcome": outcome }))]
            }
            Order::Turn { knob, value } if knob == MODES => {
                let params = json!({ "sessionId": session, "modeId": value });
                vec![self.call(Call::Mode(value), "session/set_mode", params)]
            }
            Order::Turn { knob, value } => {
                let params = json!({ "sessionId": session, "configId": knob, "value": value });
                vec![self.call(Call::Turn, "session/set_config_option", params)]
            }
            Order::SignIn(_) => Vec::new(),
        }
    }
}

fn needs_sign_in(error: &Value) -> bool {
    error.get("code").and_then(Value::as_i64) == Some(AUTH_REQUIRED)
}

fn write(message: Value) -> Act {
    Act::Write(message.to_string())
}

fn reply(id: &Value, result: Value) -> Act {
    write(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn cancelled(id: &Value) -> Act {
    reply(id, json!({ "outcome": { "outcome": "cancelled" } }))
}

fn refuse(id: &Value, code: i64, message: &str) -> Act {
    write(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }))
}

fn failed(error: &Value) -> Vec<Act> {
    vec![Act::Report(Event::Failed(read::reason(error)))]
}
