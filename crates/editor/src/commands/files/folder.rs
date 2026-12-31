//! 今のフォルダ。ファイルの無いバッファで、相対パスやシェルの基準になる。

use std::path::PathBuf;

use settings::Setting;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::NONE;
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{FileState, Reply, Request, Task};
use crate::outside::jobs::Answer;

/// あるかを調べているフォルダ。
pub(in crate::commands) type Wanted = Option<(Request, PathBuf)>;

const COMMAND: &str = "set-current-directory";

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(COMMAND, "Set the folder that buffers without a file work in", NONE, set).args(&[
        ArgSpec::new(Source::File, |_| "Current directory: ".into())
            .initial(|ask| paths::dir_label(ask.editor.current_dir()))
            .check(|ask, typed| {
                if is_standard(&typed) {
                    return Ok(typed);
                }
                let dir = paths::resolve_nearby(&typed, ask.editor.current_dir(), &ask.editor.env);
                Ok(dir.ok_or("A network folder cannot be the current one")?.to_string_lossy().into_owned())
            }),
    ]),
    CommandSpec::new(
        "get-current-directory",
        "Show the folder that buffers without a file work in",
        NONE,
        |c| {
            c.editor.tell_current_dir();
            Ok(())
        },
    ),
];

/// 起動したフォルダに戻す言葉か。ほかの設定と同じ。
fn is_standard(typed: &str) -> bool {
    Setting::of_command(COMMAND).and_then(|s| s.parse(typed).ok()).is_some_and(|value| value == "")
}

fn set(c: &mut Context<'_>) -> CommandResult {
    // 前に頼んだものは、後から頼んだものを上書きしない
    c.editor.features.wanted_dir = None;
    let typed = c.arg(0).to_owned();
    if is_standard(&typed) {
        c.editor.set_current_dir("");
        return Ok(());
    }
    let dir = PathBuf::from(typed);
    let request = c.editor.start(Task::Stat(vec![dir.clone()]), None, Editor::current_dir_checked);
    c.editor.features.wanted_dir = Some((request, dir));
    Ok(())
}

impl Editor {
    fn current_dir_checked(&mut self, answer: Answer, _: &mut dyn crate::outside::host::Host) {
        let wanted = self.features.wanted_dir.take_if(|(request, _)| *request == answer.request);
        let (Some((_, dir)), Reply::States(states)) = (wanted, answer.reply) else { return };
        match states.first() {
            Some(FileState::Folder) => self.set_current_dir(&dir.to_string_lossy()),
            Some(FileState::Present(_)) => self.echo(format!("{} is not a directory", dir.display())),
            _ => self.echo(format!("No such directory: {}", dir.display())),
        }
    }

    fn set_current_dir(&mut self, dir: &str) {
        if let Some(setting) = Setting::of_command(COMMAND) {
            self.change_setting(setting, dir.into());
        }
        self.features.leave_project();
        self.tell_current_dir();
    }

    fn tell_current_dir(&mut self) {
        self.echo(format!("Current directory: {}", self.current_dir().display()));
    }
}
