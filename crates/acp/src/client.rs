//! 話の進め方。何を頼んでいて、どの返事を待っているかを持つ。

use std::collections::BTreeMap;

use agent::{Act, Choice, Driver, Event, Knob, Order, Question, Rest};
use serde_json::{Value, json};

use crate::message::{
    BAD_PARAMS, INTERNAL, INVALID_REQUEST, Id, Message, NO_SUCH_METHOD, refuse, reply, write,
};
use crate::read;

const VERSION: u64 = 1;

/// 使う前にサインインが要る、という誤り。
const AUTH_REQUIRED: i64 = -32000;
const CANCELLED: i64 = -32800;

/// 答えを待つ問いの数の上限。1 度に何十も道具を使う相手はいるが、これより多ければ、答えようがない。
const QUESTIONS_MAX: usize = 100;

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
    /// 答えを待っている相手の頼みごとの番号。同じ番号は 2 つ無い。
    questions: BTreeMap<u64, Id>,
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
        write(&json!({ "jsonrpc": "2.0", "id": self.last, "method": method, "params": params }))
    }

    fn open(&mut self) -> Act {
        self.call(Call::Open, "session/new", json!({ "cwd": self.dir, "mcpServers": [] }))
    }

    /// 相手からの頼みごと。必ず返事をする。しないと、相手は待ち続ける。
    fn asked(&mut self, id: Id, method: &str, params: &Value) -> Vec<Act> {
        // 相手は番号で返事を待つので、同じ番号なら、前の問いの答えはもう待っていない
        let before = self.take_question(&id).map(|question| Act::Report(Event::Withdrawn(question)));
        before.into_iter().chain([self.question(id, method, params)]).collect()
    }

    /// 使う人に尋ねるか、断る。
    fn question(&mut self, id: Id, method: &str, params: &Value) -> Act {
        if method != "session/request_permission" {
            return refuse(Some(&id), NO_SUCH_METHOD, "Method not found");
        }
        let answers = read::answers(params);
        let Some(tool) = params.get("toolCall").and_then(read::tool).filter(|_| !answers.is_empty()) else {
            return refuse(Some(&id), BAD_PARAMS, "Invalid params");
        };
        if self.is_stopping || !self.is_mine(params) {
            return cancelled(&id);
        }
        if self.questions.len() >= QUESTIONS_MAX {
            return refuse(Some(&id), INTERNAL, "Too many questions");
        }
        self.last += 1;
        self.questions.insert(self.last, id);
        Act::Report(Event::Asked(Question { id: self.last, tool, answers }))
    }

    /// その番号の問いを、もう待っていないことにする。
    fn take_question(&mut self, id: &Id) -> Option<u64> {
        let question =
            self.questions.iter().find(|(_, asked)| *asked == id).map(|(question, _)| *question)?;
        self.questions.remove(&question).map(|_| question)
    }

    fn is_mine(&self, params: &Value) -> bool {
        self.session.is_some() && read::text(params, "sessionId") == self.session
    }

    /// 相手が頼みごとを取り下げた。それにも返事が要る。
    fn withdrawn(&mut self, params: &Value) -> Vec<Act> {
        let id = params.get("requestId").cloned().and_then(Id::read);
        let question = id.and_then(|id| Some((self.take_question(&id)?, id)));
        question.map_or(Vec::new(), |(question, id)| {
            vec![refuse(Some(&id), CANCELLED, "Request cancelled"), Act::Report(Event::Withdrawn(question))]
        })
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
            // 会話の途中なら、その続きから話す。始め直すと、見えている話を相手だけが忘れる
            (Call::SignIn, Ok(_)) if self.session.is_some() => vec![Act::Report(Event::Ready)],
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
        match Message::read(line) {
            Some(Message::Asked { id, method, params }) => self.asked(id, &method, &params),
            Some(Message::Unanswerable) => vec![refuse(None, INVALID_REQUEST, "Invalid Request")],
            Some(Message::Told { method, params }) => self.told(&method, &params),
            Some(Message::Answered { id, result }) => {
                let call = self.calls.remove(&id);
                call.map(|call| self.answered(call, result.as_ref())).unwrap_or_default()
            }
            None => Vec::new(),
        }
    }

    fn tell(&mut self, order: Order) -> Vec<Act> {
        match (order, self.session.clone()) {
            // 会話を始める前に要る
            (Order::SignIn(method), _) => {
                vec![self.call(Call::SignIn, "authenticate", json!({ "methodId": method }))]
            }
            (_, None) => vec![Act::Report(Event::Failed("The agent is not ready yet".into()))],
            (Order::Say(text), Some(session)) => {
                self.is_stopping = false;
                let prompt = json!([{ "type": "text", "text": text }]);
                let params = json!({ "sessionId": session, "prompt": prompt });
                vec![self.call(Call::Say, "session/prompt", params)]
            }
            (Order::Stop, Some(session)) => {
                self.is_stopping = self.calls.values().any(|call| *call == Call::Say);
                let mut acts = self.drop_questions();
                let params = json!({ "sessionId": session });
                acts.push(write(&json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": params })));
                acts
            }
            (Order::Answer { question, answer }, Some(_)) => {
                let Some(id) = self.questions.remove(&question) else { return Vec::new() };
                let outcome = json!({ "outcome": "selected", "optionId": answer });
                vec![reply(&id, json!({ "outcome": outcome }))]
            }
            (Order::Turn { knob, value }, Some(session)) if knob == MODES => {
                let params = json!({ "sessionId": session, "modeId": value });
                vec![self.call(Call::Mode(value), "session/set_mode", params)]
            }
            (Order::Turn { knob, value }, Some(session)) => {
                let params = json!({ "sessionId": session, "configId": knob, "value": value });
                vec![self.call(Call::Turn, "session/set_config_option", params)]
            }
        }
    }
}

fn needs_sign_in(error: &Value) -> bool {
    error.get("code").and_then(Value::as_i64) == Some(AUTH_REQUIRED)
}

fn cancelled(id: &Id) -> Act {
    reply(id, json!({ "outcome": { "outcome": "cancelled" } }))
}

fn failed(error: &Value) -> Vec<Act> {
    vec![Act::Report(Event::Failed(read::reason(error)))]
}
