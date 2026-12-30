//! 引数の宣言でよく使う部品。

use text::Pattern;

use crate::command::{ArgSpec, Source};
use crate::editor::Editor;
use crate::paths;

/// はいかいいえ。
pub(super) const fn yes_or_no(label: fn(&Editor, &[String]) -> String) -> ArgSpec {
    ArgSpec::new(Source::Choice("yn"), label)
}

/// ファイル名。今のファイルのフォルダを入れておき、絶対パスで受け取る。
pub(super) const fn file(label: fn(&Editor, &[String]) -> String) -> ArgSpec {
    ArgSpec::new(Source::File, label).initial(|e| paths::dir_label(&e.base_dir())).check(|e, _, typed| {
        if typed.trim().is_empty() || typed.ends_with(std::path::is_separator) {
            return Err("Type a file name".into());
        }
        Ok(paths::resolve(&typed, &e.base_dir(), &e.env).to_string_lossy().into_owned())
    })
}

/// 正規表現。書き終えるまで確定できない。
pub(super) const fn regexp(label: fn(&Editor, &[String]) -> String) -> ArgSpec {
    ArgSpec::new(Source::Text, label).check(|_, _, typed| {
        if typed.is_empty() {
            return Err("Empty regexp".into());
        }
        Pattern::regexp(&typed, false).map_err(|e| e.to_string())?;
        Ok(typed)
    })
}

pub(super) fn number(typed: &str) -> Result<i64, String> {
    typed.trim().parse().map_err(|_| "Please enter a number".to_owned())
}
