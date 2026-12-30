//! 本文をどう変えるか。JSON を受けて JSON を返すだけなので、どこででも試せる。

use serde_json::{Value, json};

pub fn describe() -> String {
    json!({
        "name": "Shout",
        "version": "1.0.0",
        "commands": [
            { "name": "shout", "description": "Uppercase the selection, or the whole text" },
            { "name": "count-letters", "description": "Count the letters of the selection, or of the whole text" },
        ],
    })
    .to_string()
}

pub fn run(input: &str) -> String {
    answer(input).unwrap_or_else(|reason| json!({ "error": reason })).to_string()
}

fn answer(input: &str) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let text = input["text"].as_str().ok_or("There is no text")?;
    // 位置は UTF-8 のバイト数なので、そのまま Rust の文字列を切れる
    let place = |name: &str| input["selection"][name].as_u64().and_then(|at| usize::try_from(at).ok());
    let range = place("start").unwrap_or(0)..place("end").unwrap_or(text.len());
    let chosen = text.get(range.clone()).ok_or("The selection is outside the text")?;
    match input["command"].as_str() {
        Some("shout") => Ok(json!({
            "edits": [{ "start": range.start, "end": range.end, "text": chosen.to_uppercase() }],
        })),
        Some("count-letters") => {
            let count = chosen.chars().filter(|c| c.is_alphabetic()).count();
            Ok(json!({ "message": format!("{count} letters") }))
        }
        other => Err(format!("Unknown command: {other:?}")),
    }
}
