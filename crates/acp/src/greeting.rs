//! 挨拶。何ができる相手かを知る。

use agent::Later;
use serde_json::{Value, json};

/// 使う前にサインインが要る、という誤り。
const AUTH_REQUIRED: i64 = -32000;
const VERSION: u64 = 1;

/// 自分の名前と版。
#[derive(Clone, Copy, Debug)]
pub struct Me {
    pub name: &'static str,
    pub version: &'static str,
}

/// 相手のできること。
#[derive(Clone, Copy, Debug, Default)]
pub struct Can {
    /// 前の会話を、話した中身ごと開ける。
    pub loads: bool,
    /// 前の会話を、中身を届けずに続けられる。
    pub resumes: bool,
    /// 会話を開く頼みに、設定を添えられる。
    pub sets_options: bool,
    pub lists: bool,
}

impl Can {
    pub fn later(self) -> Later {
        match (self.loads || self.resumes, self.lists) {
            (false, _) => Later::Never,
            (true, false) => Later::ById,
            (true, true) => Later::Listed,
        }
    }
}

pub fn hello(me: Me) -> Value {
    // ファイルと端末は、エージェントが自分で触る。こちらの口を使わせると、使わない相手との 2 通りになる
    json!({
        "protocolVersion": VERSION,
        "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
        "clientInfo": { "name": me.name, "title": me.name, "version": me.version },
    })
}

/// 挨拶の返事を読む。言葉の版が違えば、話せない。
pub fn greeted(result: &Value) -> Result<Can, String> {
    let version = result.get("protocolVersion").and_then(Value::as_u64);
    if version != Some(VERSION) {
        let version = version.map_or("unknown".into(), |v| v.to_string());
        return Err(format!("The agent speaks another version of ACP ({version})"));
    }
    let can = result.get("agentCapabilities");
    let session = can.and_then(|can| can.get("sessionCapabilities"));
    // できるなら、空の `{}` が入っている
    let has = |name: &str| session.and_then(|s| s.get(name)).is_some_and(Value::is_object);
    Ok(Can {
        loads: can.and_then(|can| can.get("loadSession")).and_then(Value::as_bool) == Some(true),
        resumes: has("resume"),
        sets_options: has("options"),
        lists: has("list"),
    })
}

pub fn needs_sign_in(error: &Value) -> bool {
    error.get("code").and_then(Value::as_i64) == Some(AUTH_REQUIRED)
}
