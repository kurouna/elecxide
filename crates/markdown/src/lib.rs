//! Markdown を読んで `Document` にする。読む部品の名前が出てくるのは、このクレートだけ。

mod address;
mod inline;
mod reader;
mod slug;

use document::Document;

/// GitHub と同じ書き方を読む。どんな文字でも失敗しない。
pub fn parse(source: String) -> Document {
    // 行の番号は `\n` だけで数える
    reader::read(&text::normalize_newlines(source))
}
