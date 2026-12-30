//! JSON-RPC 2.0 の 1 通。形の合わないものを、ここから先へ通さない。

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
}

impl Message {
    /// 起こすときのプログラムは、JSON でないものも、JSON の記録も書く。版の印が無ければ、この約束のものではない。
    pub fn read(line: &str) -> Option<Self> {
        let Ok(Value::Object(mut message)) = serde_json::from_str(line) else { return None };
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
