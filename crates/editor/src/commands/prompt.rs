//! 引数の宣言でよく使う部品。

use constants::files::ENCODINGS;
use text::Pattern;

use crate::command::{Accepts, ArgSpec, Ask, Candidate, NOTHING, Picker, Source};
use crate::input::completion::filter;
use crate::paths;

/// はいかいいえ。
pub(super) const fn yes_or_no(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::Choice("yn"), label)
}

/// ファイル名。今のファイルのフォルダを入れておき、絶対パスで受け取る。
pub(super) const fn file(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::File, label).initial(|ask| paths::dir_label(&ask.editor.base_dir())).check(
        |ask, typed| {
            let e = ask.editor;
            if typed.trim().is_empty() || typed.ends_with(std::path::is_separator) {
                return Err("Type a file name".into());
            }
            Ok(paths::resolve(&typed, &e.base_dir(), &e.env).to_string_lossy().into_owned())
        },
    )
}

/// フォルダ。今のファイルのフォルダを入れておき、絶対パスで受け取る。
pub(super) const fn directory(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::File, label).initial(|ask| paths::dir_label(&ask.editor.base_dir())).check(
        |ask, typed| {
            let e = ask.editor;
            if paths::is_network(typed.trim()) {
                return Err("Network folders are not searched".into());
            }
            Ok(paths::resolve(&typed, &e.base_dir(), &e.env).to_string_lossy().into_owned())
        },
    )
}

/// 正規表現。書き終えるまで確定できない。
pub(super) const fn regexp(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::Text("regexp"), label).check(|_, typed| {
        if typed.is_empty() {
            return Err("Empty regexp".into());
        }
        Pattern::regexp(&typed, false).map_err(|e| e.to_string())?;
        Ok(typed)
    })
}

/// 前に打った文字を入れておく、自由な文字。
pub(super) const fn recalled(history: &'static str, label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::Text(history), label)
        .initial(|ask| {
            let history = ask.command.args[ask.args.len()].source.history();
            ask.editor.history.get(history).and_then(|h| h.first()).cloned().unwrap_or_default()
        })
        .check(|_, typed| if typed.trim().is_empty() { Err("Type some words".into()) } else { Ok(typed) })
}

pub(super) fn number(typed: &str) -> Result<i64, String> {
    typed.trim().parse().map_err(|_| "Please enter a number".to_owned())
}

pub(super) fn matching<'a>(all: impl IntoIterator<Item = &'a str>, typed: &str) -> Vec<Candidate> {
    filter(all, typed).into_iter().map(Candidate::from).collect()
}

/// `M-x` の候補。
pub(super) const COMMAND: Source = Source::Pick(&Picker {
    history: "command",
    candidates: |ask, typed| matching(ask.editor.catalog.names(), typed),
    accepts: Accepts::One,
    select: NOTHING,
});

/// 開いているバッファ。最近のものから並べ、今のバッファは最後に回す。
pub(super) const BUFFER: Source = Source::Pick(&Picker {
    history: "buffer",
    candidates: |ask, typed| {
        let e = ask.editor;
        let current = e.view().buffer;
        let others = e.recent.iter().filter(|b| **b != current).chain([&current]);
        matching(others.map(|b| e.buffers[b].name.as_str()), typed)
    },
    accepts: Accepts::Anything,
    select: NOTHING,
});

/// 決まった候補から 1 つ。
macro_rules! one_of {
    ($all:expr) => {
        $crate::command::Source::Pick(&$crate::command::Picker {
            history: "",
            candidates: |_, typed| $crate::commands::prompt::matching($all.iter().copied(), typed),
            accepts: $crate::command::Accepts::One,
            select: $crate::command::NOTHING,
        })
    };
}
pub(super) use one_of;

pub(super) const ENCODING: Source = one_of!(ENCODINGS);
