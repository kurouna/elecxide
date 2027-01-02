//! 過去の会話の一覧を尋ねる。会話は始めない。

use agent::{Act, Driver, Event, Order};
use serde_json::{Value, json};

use crate::greeting::{Me, greeted, hello, needs_sign_in};
use crate::message::{BROKEN, INVALID_REQUEST, Message, NO_SUCH_METHOD, refuse, write};
use crate::read;

/// 続きを返し続ける相手で、終わらなくならない。中身が 0 件のページが続く相手がいるので、少なくしない。
const PAGES_MAX: usize = 100;

#[derive(Debug)]
pub struct Historian {
    /// どのフォルダでの会話か。
    dir: String,
    me: Me,
    methods: Vec<agent::Choice>,
    /// 頼んだページの数。0 なら、挨拶の返事を待っている。
    pages: usize,
}

impl Historian {
    pub fn new(dir: impl Into<String>, name: &'static str, version: &'static str) -> Self {
        Self { dir: dir.into(), me: Me { name, version }, methods: Vec::new(), pages: 0 }
    }

    /// 頼みごとは 1 つずつなので、番号は、頼んだ数で足りる。
    fn call(&self, method: &str, params: Value) -> Act {
        write(&json!({ "jsonrpc": "2.0", "id": self.pages, "method": method, "params": params }))
    }

    fn list(&mut self, cursor: Option<String>) -> Act {
        self.pages += 1;
        let mut params = json!({ "cwd": self.dir });
        if let Some(cursor) = cursor {
            params["cursor"] = cursor.into();
        }
        self.call("session/list", params)
    }

    fn answered(&mut self, result: Result<&Value, &Value>) -> Vec<Act> {
        match result {
            Ok(result) if self.pages == 0 => {
                self.methods = read::methods(result);
                match greeted(result) {
                    Ok(can) if can.lists => vec![self.list(None)],
                    Ok(_) => vec![Act::GiveUp("The agent cannot list past conversations".into())],
                    Err(reason) => vec![Act::GiveUp(reason)],
                }
            }
            Ok(result) => {
                let next = read::text(result, "nextCursor");
                let is_cut = next.is_some() && self.pages >= PAGES_MAX;
                let next = next.filter(|_| !is_cut).map_or(Act::Done, |next| self.list(Some(next)));
                vec![Act::Report(Event::Past { found: read::past(result), is_cut }), next]
            }
            Err(error) if needs_sign_in(error) => {
                let (methods, reason) = (self.methods.clone(), read::reason(error));
                vec![Act::Report(Event::SignIn { methods, reason }), Act::Done]
            }
            Err(error) => vec![Act::GiveUp(read::reason(error))],
        }
    }
}

impl Driver for Historian {
    fn begin(&mut self) -> Vec<Act> {
        vec![self.call("initialize", hello(self.me))]
    }

    fn hear(&mut self, line: &str) -> Vec<Act> {
        match Message::read(line) {
            Some(Message::Answered { id, result }) if id == self.pages as u64 => {
                self.answered(result.as_ref())
            }
            Some(Message::Asked { id, .. }) => vec![refuse(Some(&id), NO_SUCH_METHOD, "Method not found")],
            Some(Message::Unanswerable) => vec![refuse(None, INVALID_REQUEST, "Invalid Request")],
            Some(Message::Broken) => vec![Act::GiveUp(BROKEN.into())],
            Some(Message::Answered { .. } | Message::Told { .. }) | None => Vec::new(),
        }
    }

    /// 尋ねるだけなので、頼めることは無い。
    fn tell(&mut self, _: Order) -> Vec<Act> {
        Vec::new()
    }
}
