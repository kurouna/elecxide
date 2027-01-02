//! 依頼に、ファイルの名前とエージェントのコマンドを、選んで書き入れる。
//!
//! 先に `@` か `/` を本文に入れてから尋ねる。やめれば、打った文字だけが残る。

use std::collections::HashSet;
use std::path::{MAIN_SEPARATOR_STR, PathBuf};

use ::agent::{Choice, visible};
use constants::agent::TITLE_CHARS;

use super::intake::title_of;
use super::{COMMAND, MENTION, NOT_RUNNING, PICK_COMMAND, PICK_FILE, TYPE_COMMAND, TYPE_MENTION};
use crate::command::{Accepts, ArgSpec, Candidate, CommandResult, CommandSpec, Context, Picker, Source};
use crate::commands::prompt::{files_came, matching, narrowed};
use crate::commands::{INTERNAL, NONE, SELF_INSERT};
use crate::editor::Editor;
use crate::event::{Reply, Request, Task};
use crate::model::buffer::BufferId;
use crate::model::listing::{Target, Thing};
use crate::model::marks::Span;
use crate::model::undo::EditKind;

const MOVED: &str = "The message has changed: type it again";
const NOT_AT_START: &str = "A command goes at the start of a message";

/// 名前を並べるフォルダと、届いているファイル。
#[derive(Debug, Default)]
pub(super) struct Files {
    dir: PathBuf,
    /// `/` 区切りの、`dir` からのパス。
    found: Vec<String>,
    is_complete: bool,
}

/// 選んだものと置き換える、`@` か `/` の所。
#[derive(Debug)]
struct Place {
    buffer: BufferId,
    sign: Span,
}

/// 同じ所を指すものは、2 つ作らない。
impl PartialEq for Place {
    fn eq(&self, other: &Self) -> bool {
        self.buffer == other.buffer && self.sign.range() == other.sign.range()
    }
}

impl Thing for Place {}

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(MENTION, "Add the name of a file to the message for the agent", NONE, |c| {
        let dir = c.editor.agent_dir()?;
        ask_for_file(c, dir)
    })
    .requires(in_message),
    CommandSpec::new(COMMAND, "Start the message with a command of the agent", NONE, |c| {
        let agent =
            c.editor.features.agent.current().filter(|agent| agent.is_running()).ok_or(NOT_RUNNING)?;
        if agent.commands.is_empty() {
            return Err(format!("{} has not offered any commands", agent.name()));
        }
        if c.editor.typing_at() > 0 {
            return Err(NOT_AT_START.into());
        }
        type_then(c, "/", PICK_COMMAND)
    })
    .requires(in_message),
    CommandSpec::new(TYPE_MENTION, "Type @ and choose a file where a name can start", INTERNAL, |c| {
        let at = c.editor.typing_at();
        let text = c.editor.buffer().text();
        let before = text.slice(text.line_start(text.line_of(at))..at).chars().next_back();
        if c.prefix.is_some() || !opens_mention(before) {
            return type_char(c, "@");
        }
        match c.editor.agent_dir() {
            Ok(dir) => ask_for_file(c, dir),
            Err(why) => {
                type_char(c, "@")?;
                c.echo(why);
                Ok(())
            }
        }
    }),
    CommandSpec::new(TYPE_COMMAND, "Type / and choose a command at the start of a message", INTERNAL, |c| {
        let has_commands = c.editor.features.agent.current().is_some_and(|a| !a.commands.is_empty());
        if c.prefix.is_none() && has_commands && c.editor.typing_at() == 0 {
            return type_then(c, "/", PICK_COMMAND);
        }
        type_char(c, "/")
    }),
    CommandSpec::new(PICK_FILE, "Write the name of this file in the message", INTERNAL, |c| {
        let agent = c.editor.features.agent.current_mut().ok_or(NOT_RUNNING)?;
        let Files { dir, found, .. } = std::mem::take(&mut agent.files);
        let name = c.arg(0);
        if name.is_empty() {
            return Ok(());
        }
        if !found.iter().any(|one| one == name) {
            return write(c, &format!("@{name}"));
        }
        let (path, written) = (dir.join(name.replace('/', MAIN_SEPARATOR_STR)), mention_of(name));
        write(c, &written)?;
        c.editor.note_mention(path, written, dir);
        Ok(())
    })
    .args(&[ArgSpec::new(
        Source::Pick(&Picker {
            history: "",
            candidates: |ask, typed| {
                let agent = ask.editor.features.agent.current();
                narrowed(agent.map_or(&[], |agent| &agent.files.found), ask, typed)
            },
            accepts: Accepts::Anything,
            select: |_, _, all| (!all.is_empty()).then_some(0),
        }),
        |_| "Mention file: ".into(),
    )
    // 名前のつもりでなければ、打ったまま入れる。並び終わるまでは、どちらか分からない
    .check(|ask, name| {
        let files = ask.editor.features.agent.current().map(|agent| &agent.files).ok_or(NOT_RUNNING)?;
        let is_known = files.is_complete || files.found.contains(&name);
        is_known.then_some(name).ok_or_else(|| "Still looking for files: try again".into())
    })
    .prepare(Editor::list_mentions)])
    .aborted(|e| {
        // 大きなフォルダの名前を、持ち続けない
        e.features.agent.iter_mut().for_each(|agent| agent.files = Files::default());
    }),
    CommandSpec::new(PICK_COMMAND, "Write this command in the message", INTERNAL, |c| {
        if c.arg(0).is_empty() {
            return Ok(());
        }
        let is_at_start = place(c)?.sign.range().start == 0;
        is_at_start.then_some(()).ok_or(NOT_AT_START)?;
        write(c, &format!("/{}", c.arg(0)))
    })
    .args(&[ArgSpec::new(
        Source::Pick(&Picker {
            history: "",
            candidates: |ask, typed| {
                let all = commands(ask.editor).iter().map(|command| command.name.as_str());
                matching(all, typed).into_iter().collect::<Vec<Candidate>>()
            },
            accepts: Accepts::Anything,
            select: |_, _, all| (!all.is_empty()).then_some(0),
        }),
        |_| "Command of the agent: ".into(),
    )
    .about(|ask, name| {
        let meant = commands(ask.editor).iter().find(|command| command.name == name);
        [meant.map(|command| command.about.clone()).unwrap_or_default(), String::new()]
    })]),
];

/// 打った `@` が、名前の始まりか。メールアドレスや文の途中では、ただの文字。
fn opens_mention(before: Option<char>) -> bool {
    before.is_none_or(char::is_whitespace)
}

/// 依頼に書く形。空白があれば囲む。
pub(super) fn mention_of(name: &str) -> String {
    if name.contains(char::is_whitespace) { format!("@\"{name}\"") } else { format!("@{name}") }
}

/// 選べるもの。名前は依頼にそのまま入るので、見えない文字や空白のあるものと、長すぎるものは除く。
pub(super) fn usable(all: Vec<Choice>) -> Vec<Choice> {
    let (mut kept, mut known) = (Vec::new(), HashSet::new());
    for one in all {
        let is_plain =
            (1..=TITLE_CHARS).contains(&one.name.chars().count()) && !one.name.contains(char::is_whitespace);
        if is_plain && visible(&one.name) == one.name && known.insert(one.name.clone()) {
            kept.push(Choice { about: title_of(&one.about), ..one });
        }
    }
    kept
}

fn commands(editor: &Editor) -> &[Choice] {
    editor.features.agent.current().map_or(&[], |agent| &agent.commands)
}

fn in_message(editor: &Editor) -> CommandResult {
    let is_there = editor.features.agent.current().is_some_and(|a| a.composer == editor.view().buffer);
    is_there.then_some(()).ok_or_else(|| "Use this in the message for the coding agent".into())
}

fn type_char(c: &mut Context<'_>, text: &str) -> CommandResult {
    (SELF_INSERT.run)(&mut Context {
        editor: c.editor,
        host: c.host,
        prefix: c.prefix,
        args: &[text.to_owned()],
        command: SELF_INSERT.name,
        previous: c.previous,
        subject: None,
    })
}

fn ask_for_file(c: &mut Context<'_>, dir: PathBuf) -> CommandResult {
    let agent = c.editor.features.agent.current_mut().ok_or(NOT_RUNNING)?;
    agent.files = Files { dir, ..Files::default() };
    type_then(c, "@", PICK_FILE)
}

/// `text` を入れて、それと置き換えるものを `picker` で尋ねる。
fn type_then(c: &mut Context<'_>, text: &str, picker: &str) -> CommandResult {
    c.prefix = None;
    type_char(c, text)?;
    // 入れると、選んでいた所が消えたり、行が折り返して字下げが付いたりする
    let (buffer, end) = (c.editor.view().buffer, c.editor.view().cursor);
    let sign = c.editor.pane().buffer.span(end.saturating_sub(text.len())..end);
    let spec = c.editor.commands().get(picker).ok_or(NOT_RUNNING)?;
    c.editor.go_on(Some(Target::own(Place { buffer, sign })), spec, None, Vec::new(), c.host);
    Ok(())
}

fn place<'a>(c: &'a Context<'_>) -> Result<&'a Place, String> {
    c.subject.as_ref().and_then(Target::get::<Place>).ok_or_else(|| MOVED.into())
}

/// 先に入れた 1 文字を、選んだものと置き換える。
fn write(c: &mut Context<'_>, written: &str) -> CommandResult {
    let Place { buffer, sign } = place(c)?;
    let range = sign.range();
    // 依頼を書き直すと、場所は潰れる
    if c.editor.view().buffer != *buffer || range.is_empty() {
        return Err(MOVED.into());
    }
    let written = format!("{written} ");
    let end = range.start + written.len();
    c.editor.pane().replace_to(range, &written, EditKind::Paste, end);
    Ok(())
}

impl Editor {
    /// 次に打つ文字の入る所。
    fn typing_at(&self) -> usize {
        let view = self.view();
        view.region(self.buffer().text()).map_or(view.cursor, |region| region.start)
    }

    fn list_mentions(&mut self) -> Option<Request> {
        let agent = self.features.agent.current()?;
        let (shown, dir) = (agent.shown, agent.files.dir.clone());
        let task = Task::ListFiles { dir, is_whole_project: false };
        Some(self.start(task, Some(shown), |e, answer, _| {
            let asked = answer.owner.and_then(|id| e.features.agent.get_mut(id));
            let Some(agent) = asked else { return };
            agent.files.is_complete = answer.is_last;
            if let Reply::Files(list) = answer.reply {
                let notice = files_came(&mut agent.files.found, list, answer.is_last, "in this folder");
                e.candidates_came(answer.request, notice);
            }
        }))
    }
}
