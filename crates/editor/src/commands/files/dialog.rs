//! OS の画面で選んで、開くか保存する。

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::TEXT;
use crate::event::{FileDialog, Reply};
use crate::model::buffer::BufferId;
use crate::outside::files::{OpenPlan, OpenUse, Pane, Saves};
use crate::outside::jobs::{Answer, Receiver};

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("find-file-dialog", "Open a file chosen in the system dialog", TEXT, |c| {
        let dir = c.editor.base_dir();
        show(c, FileDialog::Open { dir }, None, |e, answer, _| {
            let Some(path) = chosen(e, answer) else { return };
            let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
            e.start_opening(OpenPlan { path, usage });
        })
    }),
    CommandSpec::new(
        "write-file-dialog",
        "Save the buffer to a file chosen in the system dialog",
        TEXT,
        |c| {
            let id = c.editor.view().buffer;
            c.editor.check_savable(id)?;
            let name = c.editor.buffer().path.as_deref().and_then(std::path::Path::file_name);
            let name = name.map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let dir = c.editor.base_dir();
            show(c, FileDialog::Save { dir, name }, Some(id), |e, answer, _| {
                let Some(id) = answer.owner else { return };
                let Some(path) = chosen(e, answer) else { return };
                if let Err(reason) = e.save(id, path, Saves::Overwriting) {
                    e.echo(reason);
                }
            })
        },
    ),
];

/// 画面を出す。2 つ重ねると、どちらに答えているのか分からなくなる。
fn show(
    c: &mut Context<'_>,
    choice: FileDialog,
    owner: Option<BufferId>,
    receiver: Receiver,
) -> CommandResult {
    if c.editor.features.dialog.is_some_and(|request| c.editor.jobs.is_running(request)) {
        return Err("A file dialog is already open".into());
    }
    c.editor.features.dialog = Some(c.editor.choose(choice, owner, receiver));
    Ok(())
}

fn chosen(e: &mut crate::editor::Editor, answer: Answer) -> Option<std::path::PathBuf> {
    let Reply::Chosen(result) = answer.reply else { return None };
    result.unwrap_or_else(|reason| {
        e.echo(format!("Cannot show the file dialog: {reason}"));
        None
    })
}
