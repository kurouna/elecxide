//! 話の進め方。何を頼んでいて、どの返事を待っているかを持つ。

use std::collections::BTreeMap;

use agent::{Act, Choice, Driver, Event, Knob, Opening, Order, Question, Rest, Role, Speaker};
use serde_json::{Value, json};

use crate::greeting::{Can, Me, greeted, hello, needs_sign_in};
use crate::message::{
    BAD_PARAMS, INTERNAL, INVALID_REQUEST, Id, Message, NO_SUCH_METHOD, refuse, reply, write,
};
use crate::read;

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

/// 会話の開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    New,
    /// 前に話したことが、返事より先に届く。
    Load,
    Resume,
}

#[derive(Debug)]
pub struct Client {
    /// 仕事をするフォルダ。
    dir: String,
    me: Me,
    opening: Opening,
    can: Can,
    way: Way,
    /// 前の会話を続けられないわけ。決まったら、新しく始める。
    refusal: Option<String>,
    /// まだ戻していない設定。
    unset: Vec<Knob>,
    /// 依頼を受けられる。番号は開く前に決まるので、別に持つ。
    is_open: bool,
    last: u64,
    calls: BTreeMap<u64, Call>,
    /// 会話の番号。続きを開くなら、頼むときに決まる。前の話は、返事より先に届く。
    session: Option<String>,
    methods: Vec<Choice>,
    knobs: Vec<Knob>,
    /// 答えを待っている相手の頼みごとの番号。同じ番号は 2 つ無い。
    questions: BTreeMap<u64, Id>,
    is_stopping: bool,
    /// モードを変えるよう頼んだ後に、相手が今のモードを知らせてきた。返事に値は無く、知らせは返事より先に届くことがある。
    has_told_mode: bool,
}

impl Client {
    pub fn new(dir: impl Into<String>, name: &'static str, version: &'static str, opening: Opening) -> Self {
        Self {
            dir: dir.into(),
            me: Me { name, version },
            opening,
            can: Can::default(),
            way: Way::New,
            refusal: None,
            unset: Vec::new(),
            is_open: false,
            last: 0,
            calls: BTreeMap::new(),
            session: None,
            methods: Vec::new(),
            knobs: Vec::new(),
            questions: BTreeMap::new(),
            is_stopping: false,
            has_told_mode: false,
        }
    }

    fn call(&mut self, call: Call, method: &str, params: Value) -> Act {
        self.last += 1;
        self.calls.insert(self.last, call);
        write(&json!({ "jsonrpc": "2.0", "id": self.last, "method": method, "params": params }))
    }

    /// 頼まれたとおりに開く。相手ができないか、断られた後なら、新しく始める。
    fn open(&mut self) -> Act {
        let mut params = json!({ "cwd": self.dir, "mcpServers": [] });
        self.unset = self.opening.knobs().to_vec();
        // ほかの設定は、モデルを変えると変わることがある。モードは、最後に残ったものが正しくなければならない
        self.unset.sort_by_key(|knob| match knob.role {
            Role::Model => 0,
            Role::Other => 1,
            Role::Mode => 2,
        });
        if let Opening::Again { id, replays, .. } = &self.opening {
            let can = self.can;
            if !can.loads && !can.resumes && self.refusal.is_none() {
                self.refusal = Some("The agent cannot go on with a past conversation".into());
            }
            if self.refusal.is_none() {
                self.way = if can.loads && (*replays || !can.resumes) { Way::Load } else { Way::Resume };
                self.session = Some(id.clone());
                params["sessionId"] = json!(id);
                let options = self.options();
                if !options.is_empty() {
                    params["configOptions"] = options.into();
                }
                let method = if self.way == Way::Load { "session/load" } else { "session/resume" };
                return self.call(Call::Open, method, params);
            }
        }
        (self.way, self.session) = (Way::New, None);
        self.call(Call::Open, "session/new", params)
    }

    /// 続きを開く頼みに添える設定。受け取れない相手なら空。
    fn options(&self) -> Vec<Value> {
        let knobs = self.opening.knobs().iter().filter(|knob| self.can.sets_options && knob.id != MODES);
        knobs.map(|knob| json!({ "configId": knob.id, "value": knob.value })).collect()
    }

    /// 前に話したことを、見せてもらうことになっているか。
    fn is_replay_wanted(&self) -> bool {
        self.way == Way::Load && matches!(self.opening, Opening::Again { replays: true, .. })
    }

    /// 戻す設定を 1 つ頼む。1 つ変えると、ほかの値も変わりうるので、そのつど今の値と比べる。残っていなければ、話せるようにする。
    fn restore(&mut self) -> Vec<Act> {
        while !self.unset.is_empty() {
            let wanted = self.unset.remove(0);
            let now = self.knobs.iter().find(|knob| knob.id == wanted.id);
            let is_offered = |knob: &Knob| knob.choices.iter().any(|choice| choice.id == wanted.value);
            if now.is_some_and(|now| now.value != wanted.value && is_offered(now))
                && let Some(session) = self.session.clone()
            {
                return vec![self.turn(&session, wanted.id, wanted.value)];
            }
        }
        self.opened()
    }

    fn turn(&mut self, session: &str, knob: String, value: String) -> Act {
        if knob == MODES {
            self.has_told_mode = false;
            let params = json!({ "sessionId": session, "modeId": value });
            return self.call(Call::Mode(value), "session/set_mode", params);
        }
        let params = json!({ "sessionId": session, "configId": knob, "value": value });
        self.call(Call::Turn, "session/set_config_option", params)
    }

    /// 開き終わった。設定が戻ったかは、断られたかではなく、今の値で決める。
    fn opened(&mut self) -> Vec<Act> {
        self.is_open = true;
        let mut holds = self.refusal.take();
        let mut notes = Vec::new();
        if self.way == Way::Resume && matches!(self.opening, Opening::Again { replays: true, .. }) {
            notes.push("The agent goes on, but cannot show what was said before".to_owned());
        }
        for knob in self.opening.knobs() {
            let now = self.knobs.iter().find(|now| now.id == knob.id);
            if now.is_some_and(|now| now.value == knob.value) {
                continue;
            }
            let now = now.map_or("not offered any more", |now| now.shown());
            let lost = format!("{} was {}, and now is {now}", knob.name, knob.shown());
            // 前と違うモードで続けると、尋ねずに書き換えることがある
            if knob.role == Role::Mode && holds.is_none() {
                holds = Some(lost);
            } else {
                notes.push(lost);
            }
        }
        let id = self.session.clone().unwrap_or_default();
        let opened = Event::Opened { id, remembers: self.way != Way::New, holds, later: self.can.later() };
        let notes = notes.into_iter().map(Event::Failed);
        [opened].into_iter().chain(notes).chain([Event::Ready]).map(Act::Report).collect()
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
        if self.is_stopping || !self.is_open || !self.is_mine(params) {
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
            let Some(mode) = read::text(update, "currentModeId") else { return Vec::new() };
            self.has_told_mode = true;
            return vec![self.turned(MODES, mode)];
        }
        match read::update(update) {
            Some(Event::Knobs(knobs)) => vec![self.set_knobs(knobs)],
            // 働いている間に、こちらの依頼をそのまま返す相手がいる
            Some(Event::Said { who: Speaker::User, .. }) if self.is_open => Vec::new(),
            Some(Event::Said { .. } | Event::Tool(_) | Event::Plan(_))
                if !self.is_open && !self.is_replay_wanted() =>
            {
                Vec::new()
            }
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
                self.methods = read::methods(result);
                match greeted(result) {
                    Ok(can) => self.can = can,
                    Err(reason) => return vec![Act::GiveUp(reason)],
                }
                vec![self.open()]
            }
            (Call::Open, Ok(result)) => {
                if self.way == Way::New {
                    self.session = read::text(result, "sessionId");
                }
                if self.session.is_none() {
                    return vec![Act::GiveUp("The agent did not start a session".into())];
                }
                let knobs = read::offered(result, MODES);
                // 続きを開いた返事に無ければ、途中で届いたものが今の設定
                let is_told = !knobs.is_empty() || self.way == Way::New;
                let told = is_told.then(|| self.set_knobs(knobs));
                told.into_iter().chain(self.restore()).collect()
            }
            (Call::Open, Err(error)) if needs_sign_in(error) => vec![self.sign_in(read::reason(error))],
            (Call::Open, Err(error)) if self.way != Way::New => {
                // もう無い設定を添えただけかもしれない。添えずに開けば、後で 1 つずつ戻せる
                let is_about_options = error.get("code").and_then(Value::as_i64) == Some(BAD_PARAMS);
                if is_about_options && !self.options().is_empty() {
                    self.can.sets_options = false;
                } else {
                    self.refusal = Some(read::reason(error));
                }
                self.knobs.clear();
                vec![self.open()]
            }
            (Call::Initialize | Call::Open, Err(error)) => vec![Act::GiveUp(read::reason(error))],
            // 会話の途中なら、その続きから話す。始め直すと、見えている話を相手だけが忘れる
            (Call::SignIn, Ok(_)) if self.is_open => vec![Act::Report(Event::Ready)],
            (Call::SignIn, Ok(_)) => vec![self.open()],
            // もう 1 度、方法を選べる
            (Call::SignIn, Err(error)) => {
                failed(error).into_iter().chain([self.sign_in(String::new())]).collect()
            }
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
                acts.extend(result.err().filter(|e| needs_sign_in(e)).map(|_| self.sign_in(String::new())));
                acts
            }
            (call @ (Call::Turn | Call::Mode(_)), result) => {
                let mut acts = match (call, result) {
                    (Call::Mode(mode), Ok(_)) if !self.has_told_mode => vec![self.turned(MODES, mode)],
                    (Call::Turn, Ok(result)) if result.get("configOptions").is_some() => {
                        vec![self.set_knobs(read::knobs(result))]
                    }
                    (_, Ok(_)) => Vec::new(),
                    (_, Err(error)) if self.is_open => failed(error),
                    // 戻せたかは、開き終わるときに見る
                    (_, Err(_)) => Vec::new(),
                };
                if !self.is_open {
                    acts.extend(self.restore());
                }
                acts
            }
        }
    }

    /// サインインしてもらう。こちらでできる方法が無ければ、空のまま伝える。
    fn sign_in(&self, reason: String) -> Act {
        Act::Report(Event::SignIn { methods: self.methods.clone(), reason })
    }

    fn drop_questions(&mut self) -> Vec<Act> {
        std::mem::take(&mut self.questions).values().map(cancelled).collect()
    }
}

impl Driver for Client {
    fn begin(&mut self) -> Vec<Act> {
        vec![self.call(Call::Initialize, "initialize", hello(self.me))]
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
        match (order, self.session.clone().filter(|_| self.is_open)) {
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
            (Order::Turn { knob, value }, Some(session)) => vec![self.turn(&session, knob, value)],
        }
    }
}

fn cancelled(id: &Id) -> Act {
    reply(id, json!({ "outcome": { "outcome": "cancelled" } }))
}

fn failed(error: &Value) -> Vec<Act> {
    vec![Act::Report(Event::Failed(read::reason(error)))]
}
