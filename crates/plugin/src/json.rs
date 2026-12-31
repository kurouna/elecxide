//! プラグインの書いた JSON を読む。何が書いてあっても、メモリと時間を使い切らない。

use constants::plugin::{MAX_ERROR_LINES, MAX_MESSAGE, MAX_NAME, MAX_OUTPUT_VALUES};
use serde_json::{Map, Value};

/// 決まった欄だけを持つもの。
#[derive(Debug)]
pub struct Fields {
    /// 誤りを知らせるときの呼び名。
    what: &'static str,
    map: Map<String, Value>,
}

/// 最も外側の `{…}` を読む。
pub fn parse(json: &str, what: &'static str, known: &[&str]) -> Result<Fields, String> {
    if values_in(json) > MAX_OUTPUT_VALUES {
        return Err(format!("{what} has over {MAX_OUTPUT_VALUES} values"));
    }
    let value = serde_json::from_str(json).map_err(|e| format!("{what} is not valid JSON ({e})"))?;
    fields(value, what, known)
}

/// 知らない欄は、書き間違いなので断る。黙って飛ばすと、書いた人は効かないわけが分からない。
pub fn fields(value: Value, what: &'static str, known: &[&str]) -> Result<Fields, String> {
    let Value::Object(map) = value else { return Err(format!("{what} must be an object")) };
    match map.keys().find(|key| !known.contains(&key.as_str())) {
        Some(key) => Err(format!("{what} has an unknown field {:?}", clean(key, MAX_NAME))),
        None => Ok(Fields { what, map }),
    }
}

impl Fields {
    /// 欄を取り出す。`null` は、無いのと同じ。
    fn take(&mut self, name: &str) -> Option<Value> {
        self.map.remove(name).filter(|value| !value.is_null())
    }

    pub fn text(&mut self, name: &str) -> Result<Option<String>, String> {
        match self.take(name) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(format!("{}: {name} must be a string", self.what)),
        }
    }

    pub fn position(&mut self, name: &str) -> Result<Option<usize>, String> {
        let Some(value) = self.take(name) else { return Ok(None) };
        let at = value.as_u64().and_then(|n| usize::try_from(n).ok());
        at.map(Some).ok_or_else(|| format!("{}: {name} must be a whole number, 0 or more", self.what))
    }

    pub fn list(&mut self, name: &str) -> Result<Vec<Value>, String> {
        match self.take(name) {
            None => Ok(Vec::new()),
            Some(Value::Array(all)) => Ok(all),
            Some(_) => Err(format!("{}: {name} must be a list", self.what)),
        }
    }
}

/// 値の数の、多めの見積もり。文字列の外の区切りを数える。
fn values_in(json: &str) -> usize {
    let (mut count, mut in_string, mut bytes) = (1, false, json.bytes());
    while let Some(b) = bytes.next() {
        match b {
            b'\\' if in_string => _ = bytes.next(),
            b'"' => in_string = !in_string,
            b'[' | b'{' | b',' if !in_string => count += 1,
            _ => {}
        }
    }
    count
}

/// 見えないか、並びを変える文字。
fn is_odd(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{61c}' | '\u{200b}' | '\u{2060}' | '\u{feff}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// 動かす仕組みの言う誤りを、見せられるものにする。中には、プラグインの書いた文字がそのまま入っている。
///
/// 行と、行の中の並びは残す。何文字目が悪いかを、下の行の `^` で指すものがある。
pub fn readable(error: &str) -> String {
    let line = |line: &str| -> String {
        line.chars().take(MAX_MESSAGE).map(|c| if is_odd(c) { ' ' } else { c }).collect()
    };
    error.lines().take(MAX_ERROR_LINES).map(line).collect::<Vec<_>>().join("\n")
}

/// 1 行で見せられる文字にする。制御文字と、並びを変える文字は空白にする。
pub fn clean(s: &str, most: usize) -> String {
    let mut out = String::new();
    // 切った後に見る分だけで足りる。長い知らせを、全部は写さない
    for word in s.split(|c: char| c.is_whitespace() || is_odd(c)).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().take(most + 1));
        if out.chars().count() > most {
            let cut: String = out.chars().take(most.saturating_sub(1)).collect();
            return cut + "…";
        }
    }
    out
}
