//! llama-server に尋ねることと、その答えの読み方。

use constants::translate::{ANSWER_FLOOR, ANSWER_LEAST, ANSWER_TIMES, CONTEXT, HEAD_BYTES, REASON_CHARS};
use serde_json::{Value, json};

use crate::http::Request;
use crate::{Prompt, STOPS};

/// モデルを読み終えたか。終えていれば 200 が返る。
pub fn health() -> Request {
    Request { path: "/health", body: None }
}

/// 動いているモデルと、その設定。
pub fn props() -> Request {
    Request { path: "/props", body: None }
}

/// 数えてもらう。始まりの印も、`complete` と同じように数に入れる。
pub fn tokenize(text: &str) -> Request {
    post("/tokenize", &json!({ "content": text, "add_special": true }))
}

/// 続きを書いてもらう。答えは `Completion` で読む。
pub fn complete(prompt: &Prompt, limit: usize) -> Request {
    let body = json!({
        "prompt": prompt.0,
        "stream": true,
        "temperature": 0,
        "n_predict": limit,
        "stop": STOPS,
        "cache_prompt": true,
    });
    post("/completion", &body)
}

fn post(path: &'static str, body: &Value) -> Request {
    Request { path, body: Some(body.to_string()) }
}

/// 訳文に使ってよい長さ。`None` なら、読む分だけで埋まってしまう。
pub fn room(context: u32, source: usize, prompt: usize) -> Option<usize> {
    let left = usize::try_from(context).ok()?.checked_sub(prompt).filter(|left| *left >= ANSWER_LEAST)?;
    Some(left.min(ANSWER_FLOOR.max(source.saturating_mul(ANSWER_TIMES))))
}

/// `tokenize` の答え。
pub fn count(body: &[u8]) -> Option<usize> {
    let body: Value = serde_json::from_slice(body).ok()?;
    Some(body.get("tokens")?.as_array()?.len())
}

/// `props` の答えから、1 度に読める長さ。PLaMo 3 Translate でなければ `None`。
pub fn context_of(body: &[u8]) -> Option<u32> {
    let body: Value = serde_json::from_slice(body).ok()?;
    let model = body.get("model_path")?.as_str()?.to_ascii_lowercase();
    let context = body.pointer("/default_generation_settings/n_ctx").and_then(Value::as_u64);
    let context = context.and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
    model.contains("plamo-3-translate").then(|| context.unwrap_or(CONTEXT))
}

/// うまくいかなかったことの、1 行の説明。
pub fn failure(status: u16, body: &[u8]) -> String {
    let body = serde_json::from_slice::<Value>(body).unwrap_or_default();
    let reason = reason(&body);
    let reason = if reason.is_empty() { reason } else { format!(": {reason}") };
    format!("HTTP {status}{reason}")
}

fn reason(body: &Value) -> String {
    let reason = body.pointer("/error/message").and_then(Value::as_str).unwrap_or_default();
    // 改行などは、1 行の知らせを崩す
    let one_line = |c: char| if c.is_control() { ' ' } else { c };
    reason.chars().map(one_line).take(REASON_CHARS).collect()
}

/// 続きの 1 つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    pub end: Option<End>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Whole,
    /// 長さの上限で切れた。
    Cut,
    /// 続けられなくなった。欠けた訳を、できたものとして渡さない。
    Failed(String),
}

/// `complete` の答えを、届いた順に読む。どこで切れて届いてもよい。
#[derive(Debug, Default)]
pub struct Completion {
    held: Vec<u8>,
}

impl Completion {
    pub fn take(&mut self, bytes: &[u8]) -> Vec<Part> {
        let mut out = Vec::new();
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            // 行にならないものを、溜め続けない
            if self.held.len() + part.len() > HEAD_BYTES * 16 {
                self.held.clear();
                out.push(Part::failed("a line that is too long".into()));
                continue;
            }
            self.held.extend(part);
            if part.ends_with(b"\n") {
                out.extend(read(&std::mem::take(&mut self.held)));
            }
        }
        out
    }

    /// 改行の無い最後の行。
    pub fn finish(&mut self) -> Option<Part> {
        read(&std::mem::take(&mut self.held))
    }
}

impl Part {
    fn failed(why: String) -> Self {
        Self { text: String::new(), end: Some(End::Failed(why)) }
    }
}

/// `data:` の行。ほかの行と、中身の無い知らせ (`[DONE]` など) は飛ばす。
fn read(line: &[u8]) -> Option<Part> {
    let data = line.trim_ascii().strip_prefix(b"data:")?.trim_ascii();
    if !data.starts_with(b"{") {
        return None;
    }
    let Ok(data) = serde_json::from_slice::<Value>(data) else {
        return Some(Part::failed("a broken line".into()));
    };
    if data.get("error").is_some_and(|error| !error.is_null()) {
        let reason = reason(&data);
        return Some(Part::failed(if reason.is_empty() { "an error".into() } else { reason }));
    }
    let text = data.get("content").and_then(Value::as_str).unwrap_or_default().to_owned();
    let is_cut = data.get("stop_type").and_then(Value::as_str) == Some("limit");
    let is_end = data.get("stop") == Some(&Value::Bool(true));
    Some(Part { text, end: is_end.then_some(if is_cut { End::Cut } else { End::Whole }) })
}
