//! 2 つの本文を左右に並べて比べる。2 つのフォルダなら、違うファイルの一覧を出す。
//!
//! 左右はふつうのペインで、見せているのもバッファそのもの。`session` が、比べ直しと、並べて送ることを受け持つ。

mod changes;
mod folders;
mod head;
mod session;

use std::path::PathBuf;

use compare::Options;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::{LAYOUT, TEXT, prompt};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{FileState, Reply, Request, Task};
use crate::model::buffer::BufferId;
use crate::model::layer::Layer;
use crate::outside::jobs::Answer;
use crate::window::windows::Configuration;

pub(in crate::commands) use changes::ChangedFile;
use changes::Waiting;
use folders::Folders;
use head::{Seeking, Tour};
use session::Session;

/// 比べているペインのキー。文字のキーで動き、本文には入らない。
pub(super) const LAYER: Layer = Layer("diff");
/// 比べながら本文を書いている間のキー。
pub(super) const EDIT_LAYER: Layer = Layer("diff-edit");
pub(super) const FOLDERS_LAYER: Layer = Layer("dir-diff");

const NOT_HERE: &str = "Not in a comparison";
/// 待っている間にほかへ移ったので、画面を取り上げなかった。
const MOVED_ON: &str = "Not compared: you moved on while the files were read";

#[derive(Debug, Default)]
pub(crate) struct Diff {
    /// 次に比べるときにも使う。
    options: Options,
    session: Option<Session>,
    folders: Option<Folders>,
    waiting: Option<Waiting>,
    seeking: Option<Seeking>,
    /// 中身を読めずに飛ばしたファイル。次に見せるものと一緒に伝える。
    skipped: Vec<String>,
    /// 何があるかを調べている、比べる 2 つ。
    asked: Option<Asked>,
    /// 比べているフォルダ。
    comparing: Option<Asked>,
}

impl Diff {
    /// 比べ始める前の画面。
    pub fn before(&mut self) -> Option<&mut Configuration> {
        self.session.as_mut().map(|session| &mut session.before)
    }
}

/// 答えを待っている、比べる 2 つ。
#[derive(Debug)]
struct Asked {
    request: Request,
    sides: [PathBuf; 2],
    /// 頼んだときに見ていたバッファ。
    from: BufferId,
}

impl Asked {
    /// この返事を待っていたものなら、取り出す。
    fn answered(slot: &mut Option<Self>, answer: &Answer) -> Option<Self> {
        slot.take_if(|asked| asked.request == answer.request)
    }
}

/// 比べているものを選んだ所。次のファイルへ動くのに使う。
#[derive(Clone, Debug)]
enum Origin {
    /// フォルダの一覧と、その中の名前。
    Folders(BufferId, String),
    /// 渡された並びから選んだのなら、それも。無ければ、Git サイドバーの一覧の中を動く。
    Change(ChangedFile, Option<Tour>),
}

/// 比べるファイルかフォルダ。
const fn side(label: fn(&crate::command::Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::File, label).check(|ask, typed| {
        let e = ask.editor;
        if typed.trim().is_empty() {
            return Err("Type a file or folder name".into());
        }
        Ok(paths::resolve(&typed, &e.base_dir(), &e.env).to_string_lossy().into_owned())
    })
}

const BUFFER: ArgSpec = ArgSpec::new(prompt::BUFFER, |_| "Compare buffer: ".into());

pub(super) const COMMANDS: &[&[CommandSpec]] = &[
    &[
        CommandSpec::new(
            "diff",
            "Compare two files side by side, or list how two folders differ",
            TEXT,
            |c| {
                let sides = [PathBuf::from(c.arg(0)), PathBuf::from(c.arg(1))];
                if let Some(asked) = c.editor.features.diff.asked.take() {
                    c.editor.cancel(asked.request);
                }
                // ほかの PC のファイルも、使う人が自分で名前を打ったのだから、`find-file` と同じく見に行く
                let request = c.editor.start(Task::Stat(sides.to_vec()), None, |e, answer, _| {
                    let Some(asked) = Asked::answered(&mut e.features.diff.asked, &answer) else { return };
                    if let Reply::States(states) = answer.reply
                        && let Err(reason) = e.compare_paths(asked, &states)
                    {
                        e.echo(reason);
                    }
                });
                c.editor.waits_for_conversion(request);
                let from = c.editor.windows.target_view().buffer;
                c.editor.features.diff.asked = Some(Asked { request, sides, from });
                Ok(())
            },
        )
        .args(&[
            side(|_| "Compare file or folder: ".into()).initial(|ask| {
                let e = ask.editor;
                let file = e.buffer().path.as_ref().map(|p| p.to_string_lossy().into_owned());
                file.unwrap_or_else(|| paths::dir_label(&e.base_dir()))
            }),
            side(|ask| format!("Compare {} with: ", paths::name_of(ask.args[0].as_ref()))).initial(|ask| {
                paths::dir_label(PathBuf::from(&ask.args[0]).parent().unwrap_or(&ask.editor.base_dir()))
            }),
        ]),
        CommandSpec::new("diff-buffers", "Compare two buffers side by side", TEXT, |c| {
            let named = |name: &str| {
                c.editor.buffers.find(|b| b.name == name).ok_or(format!("No buffer named {name}"))
            };
            let sides = [named(c.arg(0))?, named(c.arg(1))?];
            c.editor.compare_sides(sides, Vec::new(), None)
        })
        .args(&[
            BUFFER.initial(|ask| ask.editor.buffer().name.clone()),
            ArgSpec::new(prompt::BUFFER, |ask| format!("Compare {} with: ", ask.args[0])),
        ]),
        CommandSpec::new("diff-buffer-with-file", "Compare this buffer with its file on disk", TEXT, |c| {
            let id = c.editor.view().buffer;
            let path = c.editor.buffer().path.clone().ok_or("This buffer has no file")?;
            c.editor.load_beside(id, path);
            Ok(())
        }),
        CommandSpec::new("diff-next-difference", "Move to the next difference", TEXT, |c| {
            c.editor.step_difference(c.count())
        }),
        CommandSpec::new("diff-previous-difference", "Move to the previous difference", TEXT, |c| {
            c.editor.step_difference(-c.count())
        }),
        CommandSpec::new("diff-goto-source", "Edit the text of this pane while comparing it", TEXT, |c| {
            c.editor.set_editing(true)
        }),
        CommandSpec::new("diff-resume", "Stop editing and use the comparison keys again", TEXT, |c| {
            c.editor.set_editing(false)
        }),
        CommandSpec::new(
            "diff-toggle-ignore-whitespace",
            "Ignore differences in white space, or stop ignoring them",
            TEXT,
            |c| toggle(c, |o| &mut o.ignore_whitespace, ["Comparing white space", "Ignoring white space"]),
        ),
        CommandSpec::new(
            "diff-toggle-ignore-case",
            "Ignore differences in case, or stop ignoring them",
            TEXT,
            |c| toggle(c, |o| &mut o.ignore_case, ["Comparing case", "Ignoring case"]),
        ),
        CommandSpec::new(
            "diff-recompute",
            "Compare both sides again, reading files that changed on disk",
            TEXT,
            |c| c.editor.compare_again(),
        ),
        CommandSpec::new("diff-copy-a-to-b", "Copy this difference from the left to the right", TEXT, |c| {
            c.editor.copy_difference(1)
        }),
        CommandSpec::new("diff-copy-b-to-a", "Copy this difference from the right to the left", TEXT, |c| {
            c.editor.copy_difference(0)
        }),
        CommandSpec::new("diff-undo-copy", "Undo the last copied difference", TEXT, |c| c.editor.undo_copy()),
        CommandSpec::new("diff-save", "Save both sides of the comparison", TEXT, |c| c.editor.save_sides()),
        CommandSpec::new(
            "diff-next-file",
            "Compare the next file of the list this one came from",
            TEXT,
            |c| c.editor.step_file(1),
        ),
        CommandSpec::new(
            "diff-previous-file",
            "Compare the previous file of the list this one came from",
            TEXT,
            |c| c.editor.step_file(-1),
        ),
        CommandSpec::new("diff-quit", "Stop comparing and bring the panes back", LAYOUT, |c| {
            c.editor.quit_diff()
        }),
    ],
    folders::COMMANDS,
];

fn toggle(c: &mut Context<'_>, option: fn(&mut Options) -> &mut bool, [off, on]: [&str; 2]) -> CommandResult {
    let is_on = c.editor.change_options(|options| {
        let option = option(options);
        *option = !*option;
        *option
    })?;
    c.echo(if is_on { on } else { off });
    Ok(())
}

impl Editor {
    /// 次か前のファイルを比べる。
    fn step_file(&mut self, direction: i64) -> CommandResult {
        let origin = self.features.diff.session.as_ref().ok_or(NOT_HERE)?.origin.clone();
        match origin.ok_or("Not opened from a list of files")? {
            Origin::Folders(list, name) => self.step_pair(list, &name, direction),
            Origin::Change(_, Some(tour)) => self.step_tour(tour, direction),
            Origin::Change(file, None) => self.step_change(&file, direction),
        }
    }

    /// 頼んだときのバッファを、まだ見ているか。ほかへ移ったり何かを尋ねたりしていれば、画面を取り上げない。
    fn is_still_at(&self, from: BufferId) -> bool {
        self.windows.target_view().buffer == from && self.mode.prompt().is_none()
    }

    /// 調べた結果に合わせて、ファイルかフォルダを比べる。
    fn compare_paths(&mut self, asked: Asked, states: &[FileState]) -> CommandResult {
        let sides = asked.sides;
        let is_open =
            |path: &PathBuf| self.buffer_visiting(path).is_some_and(|id| !self.buffers[id].is_unread);
        let folders = states.iter().filter(|s| **s == FileState::Folder).count();
        for (path, state) in sides.iter().zip(states) {
            let is_found = matches!(state, FileState::Present(_) | FileState::Folder);
            if !is_found && !is_open(path) {
                return Err(format!("No such file: {}", path.display()));
            }
        }
        match folders {
            0 if !self.is_still_at(asked.from) => Err(MOVED_ON.into()),
            0 => {
                let mut guests = Vec::new();
                let sides = sides.map(|path| self.side_of(&path, &mut guests));
                self.compare_sides(sides, guests, None)
            }
            2 => self.compare_folders(sides, asked.from),
            _ => Err("Compare two files or two folders".into()),
        }
    }

    /// パスのバッファ。まだ無ければ名前だけのものを作り、`guests` に足す。中身は、見せれば読まれる。
    fn side_of(&mut self, path: &std::path::Path, guests: &mut Vec<BufferId>) -> BufferId {
        self.buffer_visiting(path).unwrap_or_else(|| {
            let id = self.add_unread(path);
            guests.push(id);
            id
        })
    }
}
