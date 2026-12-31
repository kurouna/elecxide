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
                let saved = e.features.dialog.take().and_then(|(_, saved)| saved);
                let Some(path) = chosen(e, answer) else { return };
                let id = saved.filter(|id| e.buffers.get(*id).is_some());
                let written = id.ok_or("Not saved: the buffer is closed".into());
                if let Err(reason) = written.and_then(|id| e.save(id, path, Saves::Overwriting)) {
                    e.echo(reason);
                }
            })
        },
    ),
];

/// 画面を出す。2 つ重ねると、どちらに答えているのか分からなくなる。
///
/// 画面は OS のもので、こちらからは閉じられない。保存するバッファが消えても、答えが届くまでは出ているものとして扱う。
fn show(
    c: &mut Context<'_>,
    choice: FileDialog,
    saved: Option<BufferId>,
    receiver: Receiver,
) -> CommandResult {
    if c.editor.features.dialog.is_some_and(|(request, _)| c.editor.jobs.is_running(request)) {
        return Err("A file dialog is already open".into());
    }
    c.editor.features.dialog = Some((c.editor.choose(choice, receiver), saved));
    Ok(())
}

fn chosen(e: &mut crate::editor::Editor, answer: Answer) -> Option<std::path::PathBuf> {
    let Reply::Chosen(result) = answer.reply else { return None };
    result.unwrap_or_else(|reason| {
        e.echo(format!("Cannot show the file dialog: {reason}"));
        None
    })
}
