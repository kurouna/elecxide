use std::ops::Range;

use constants::plugin::MAX_MESSAGE;

use crate::json::{clean, fields, parse};

/// プラグインが返したもの。まだ、本文に合うかは分からない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// どれも、渡した本文での位置。並びは問わない。
    pub edits: Vec<Edit>,
    /// 編集の後の本文での、カーソルの位置。
    pub cursor: Option<usize>,
    /// 編集の後の本文での、選択のもう一方の端。
    pub mark: Option<usize>,
    pub message: Option<String>,
    /// できなかった理由。あれば、ほかは使わない。
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// 無ければ、選んだ文字と入れ替えるか、カーソルの所に入れる。
    pub range: Option<Range<usize>>,
    pub text: String,
}

impl Output {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut all = parse(json, "The result", &["edits", "cursor", "mark", "message", "error"])?;
        let edits = all.list("edits")?.into_iter().map(|value| {
            let mut one = fields(value, "An edit", &["start", "end", "text"])?;
            let range = match (one.position("start")?, one.position("end")?) {
                (Some(start), Some(end)) => Some(start..end),
                (None, None) => None,
                _ => return Err("An edit: write both start and end, or neither".into()),
            };
            Ok(Edit { range, text: one.text("text")?.ok_or("An edit: text is missing")? })
        });
        let edits = edits.collect::<Result<_, String>>()?;
        let (cursor, mark) = (all.position("cursor")?, all.position("mark")?);
        if mark.is_some() && cursor.is_none() {
            return Err("The result: mark needs cursor".into());
        }
        let mut line = |name| all.text(name).map(|said| said.map(|s| clean(&s, MAX_MESSAGE)));
        let message = line("message")?.filter(|s| !s.is_empty());
        // わけが空でも、できなかったことは伝える
        let error = line("error")?.map(|s| if s.is_empty() { "It failed".into() } else { s });
        Ok(Self { edits, cursor, mark, message, error })
    }
}
