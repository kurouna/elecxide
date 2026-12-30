use std::ops::Range;

use serde_json::json;
use text::Text;

/// プラグインに渡すもの。頼んだ時点の写しで、位置は UTF-8 のバイト数。
#[derive(Clone, Debug)]
pub struct Input {
    /// 使う人が実行したコマンド。
    pub command: String,
    pub text: Text,
    pub cursor: usize,
    /// 選んでいる範囲。空なら `None`。
    pub selection: Option<Range<usize>>,
    /// フォルダを除いた名前。
    pub file_name: Option<String>,
    pub language: String,
}

impl Input {
    pub fn to_json(&self) -> String {
        json!({
            "command": self.command,
            "text": self.text.to_string(),
            "cursor": self.cursor,
            "selection": self.selection.as_ref().map(|s| json!({ "start": s.start, "end": s.end })),
            "fileName": self.file_name,
            "language": self.language,
        })
        .to_string()
    }

    /// どこに入れるかを書かなかった編集の範囲。選んだ文字と入れ替えるか、カーソルの所に入れる。
    pub(crate) fn here(&self) -> Range<usize> {
        self.selection.clone().unwrap_or(self.cursor..self.cursor)
    }
}
