//! 引数の宣言でよく使う部品。

use constants::files::ENCODINGS;
use constants::listing::CANDIDATE_MAX;
use text::Pattern;

use crate::command::{Accepts, ArgSpec, Ask, Candidate, NOTHING, Picker, Source};
use crate::environment::paths;
use crate::event::FileList;
use crate::input::prompt::COMMANDS;
use crate::input::prompt::completion::{filter, narrow, recent_first};

/// はいかいいえ。
pub(super) const fn yes_or_no(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::Choice("yn"), label)
}

/// 1 度に 1 つしか動かさないものが、動いているとき。
pub(super) fn ask_restart(name: &str) -> String {
    format!("{name} is still running: cancel it and start again? (y or n) ")
}

/// もうあるファイルの名前。今のファイルのフォルダを入れておき、絶対パスで受け取る。無いものを開くときは、開く側が名前を見る。
pub(super) const fn file(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::File, label)
        .initial(|ask| paths::dir_label(&ask.editor.base_dir()))
        .check(|ask, typed| Ok(typed_path(ask, &typed)?.to_string_lossy().into_owned()))
}

/// これから書くファイルの名前。使えない名前は断る。
pub(super) const fn new_file(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    file(label).check(|ask, typed| paths::named(&typed_path(ask, &typed)?))
}

fn typed_path(ask: &Ask<'_>, typed: &str) -> Result<std::path::PathBuf, String> {
    if typed.trim().is_empty() || typed.ends_with(std::path::is_separator) {
        return Err("Type a file name".into());
    }
    Ok(paths::resolve(typed, &ask.editor.base_dir(), &ask.editor.env))
}

/// すぐに読むファイル。ネットワークのものは断る。触るだけで認証情報が送られる。
pub(super) const fn nearby_file(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::File, label).initial(|ask| paths::dir_label(&ask.editor.base_dir())).check(
        |ask, typed| {
            let e = ask.editor;
            if typed.trim().is_empty() || typed.ends_with(std::path::is_separator) {
                return Err("Type a file name".into());
            }
            let file = paths::resolve_nearby(&typed, &e.base_dir(), &e.env);
            Ok(file.ok_or("Network files are not read")?.to_string_lossy().into_owned())
        },
    )
}

/// フォルダ。今のファイルのフォルダを入れておき、絶対パスで受け取る。
pub(super) const fn directory(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::File, label).initial(|ask| paths::dir_label(&ask.editor.base_dir())).check(
        |ask, typed| {
            let e = ask.editor;
            let dir = paths::resolve_nearby(&typed, &e.base_dir(), &e.env);
            Ok(dir.ok_or("Network folders are not listed")?.to_string_lossy().into_owned())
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
            ask.editor.prompts.get(history, 0).unwrap_or_default().to_owned()
        })
        .check(|_, typed| if typed.trim().is_empty() { Err("Type some words".into()) } else { Ok(typed) })
}

/// 整数。
pub(super) const fn number_of(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::Text("number"), label)
        .check(|_, typed| number(&typed).map(|n| n.to_string()))
        .latin()
}

pub(super) fn number(typed: &str) -> Result<i64, String> {
    typed.trim().parse().map_err(|_| "Please enter a number".to_owned())
}

/// 届いたファイルを足す。返すのは、候補に添える言葉。
pub(super) fn files_came(
    found: &mut Vec<String>,
    list: FileList,
    is_last: bool,
    place: &str,
) -> Option<String> {
    found.extend(list.files);
    match found.len() {
        0 if is_last => Some(format!("[No files found {place}]")),
        n if list.is_cut => Some(format!("[first {n} files]")),
        _ => None,
    }
}

/// 打った語をすべて含む名前を、並べきれる分だけ。
pub(super) fn narrowed(files: &[String], ask: &Ask<'_>, typed: &str) -> Vec<Candidate> {
    let files = files.iter().map(String::as_str);
    let found = narrow(files, typed, ask.editor.settings().case_sensitive_search);
    found.take(CANDIDATE_MAX).map(Candidate::from).collect()
}

pub(super) fn matching<'a>(all: impl IntoIterator<Item = &'a str>, typed: &str) -> Vec<Candidate> {
    filter(all, typed).into_iter().map(Candidate::from).collect()
}

/// `M-x` の候補。
pub(super) const COMMAND: Source = Source::Pick(&named(COMMANDS));

/// 名前を尋ねるだけで、動かさないコマンド。使ったものには数えない。
pub(super) const COMMAND_NAME: Source = Source::Pick(&named("command-name"));

const fn named(history: &'static str) -> Picker {
    Picker { history, candidates: commands, accepts: Accepts::One, select: NOTHING }
}

/// 最近使ったコマンドが先。
///
/// マクロを記録している間と動かしている間は、名前の順。使うたびに並びが変わると、同じ打鍵で別のものを選ぶ。
fn commands(ask: &Ask<'_>, typed: &str) -> Vec<Candidate> {
    let e = ask.editor;
    let mut names = filter(e.catalog.names(), typed);
    if !e.keyboard.macros.is_recording() && !e.keyboard.is_running_macro() {
        recent_first(&mut names, e.prompts.all(COMMANDS));
    }
    names.into_iter().map(Candidate::from).collect()
}

/// 開いているバッファ。最近のものから並べ、今のバッファは最後に回す。
pub(super) const BUFFER: Source = Source::Pick(&Picker {
    history: "buffer",
    candidates: |ask, typed| {
        let e = ask.editor;
        let current = e.view().buffer;
        let others = e.buffers.recent().filter(|b| *b != current).chain([current]);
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
