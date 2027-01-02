//! JSON-RPC 2.0 の 1 通。形の合わないものを、ここから先へ通さない。

use std::borrow::Cow;

use agent::Act;
use serde_json::{Map, Value, json};

/// JSON-RPC の決めている誤りの番号。
pub const INVALID_REQUEST: i64 = -32600;
pub const NO_SUCH_METHOD: i64 = -32601;
pub const BAD_PARAMS: i64 = -32602;
pub const INTERNAL: i64 = -32603;

/// 相手が自分の頼みごとに付けた番号。返事にそのまま書く。文字か数だけで、ほかの形のものは作れない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Id(Value);

impl Id {
    pub fn read(value: Value) -> Option<Self> {
        (value.is_string() || value.is_number()).then_some(Self(value))
    }
}

/// 届いた 1 通。
pub enum Message {
    /// 返事の要る頼みごと。
    Asked {
        id: Id,
        method: String,
        params: Value,
    },
    /// 番号がおかしく、どれへの返事かを書けない頼みごと。
    Unanswerable,
    Told {
        method: String,
        params: Value,
    },
    /// こちらの頼みごとへの返事。
    Answered {
        id: u64,
        result: Result<Value, Value>,
    },
    /// この約束のものらしいが、読めない。何が届いたのかは分からない。黙って捨てると、返事を待ち続ける。
    Broken,
}

pub const BROKEN: &str = "A message from the agent could not be read";

impl Message {
    /// 起こすときのプログラムは、JSON でないものも、JSON の記録も書く。版の印が無ければ、この約束のものではない。
    pub fn read(line: &str) -> Option<Self> {
        let line = line.trim_start_matches('\u{feff}');
        let mut message = match serde_json::from_str(line).or_else(|_| serde_json::from_str(&mended(line))) {
            Ok(Value::Object(message)) => message,
            Ok(_) => return None,
            Err(_) => {
                let is_ours = line.trim_start().starts_with('{') && line.contains("\"jsonrpc\"");
                return is_ours.then_some(Self::Broken);
            }
        };
        if message.get("jsonrpc")? != "2.0" {
            return None;
        }
        let mut take = |key: &str| Map::shift_remove(&mut message, key).filter(|value| !value.is_null());
        let (id, params) = (take("id"), take("params").unwrap_or_default());
        Some(match (take("method"), id) {
            (Some(Value::String(method)), Some(id)) => match Id::read(id) {
                Some(id) => Self::Asked { id, method, params },
                None => Self::Unanswerable,
            },
            (Some(Value::String(method)), None) => Self::Told { method, params },
            (Some(_), _) => return None,
            (None, id) => {
                let result = take("error").map_or_else(|| Ok(take("result").unwrap_or_default()), Err);
                Self::Answered { id: id?.as_u64()?, result }
            }
        })
    }
}

/// 対にならないサロゲートを、読めない文字の印に替える。JavaScript の相手は、文字列を途中で切ると、絵文字の半分を書く。
fn mended(line: &str) -> Cow<'_, str> {
    let unit = |at: usize| {
        let digits = line.get(at..at + 6)?.strip_prefix("\\u")?;
        u16::from_str_radix(digits, 16).ok()
    };
    let (mut out, mut from, mut at) = (String::new(), 0, 0);
    while let Some(next) = line[at..].find('\\') {
        at += next;
        at = match unit(at) {
            Some(0xD800..=0xDBFF) if matches!(unit(at + 6), Some(0xDC00..=0xDFFF)) => at + 12,
            Some(0xD800..=0xDFFF) => {
                out.push_str(&line[from..at]);
                out.push('\u{fffd}');
                from = at + 6;
                from
            }
            Some(_) => at + 6,
            // `\\` のように、次の 1 文字と組になる
            None => at + 1 + line[at + 1..].chars().next().map_or(0, char::len_utf8),
        };
    }
    if from == 0 { line.into() } else { (out + &line[from..]).into() }
}

pub fn write(message: &Value) -> Act {
    Act::Write(message.to_string())
}

pub fn reply(id: &Id, result: Value) -> Act {
    write(&json!({ "jsonrpc": "2.0", "id": id.0, "result": result }))
}

/// 番号の分からない頼みごとには、`null` の番号で断る。
pub fn refuse(id: Option<&Id>, code: i64, message: &str) -> Act {
    let error = json!({ "code": code, "message": message });
    write(&json!({ "jsonrpc": "2.0", "id": id.map(|id| &id.0), "error": error }))
}
