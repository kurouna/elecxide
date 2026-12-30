use std::path::PathBuf;

use constants::files::ENCODINGS;
use text::LineEnding;

use super::{NONE, WINDOWS, prompt};
use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source, Traits};
use crate::editor::Editor;
use crate::files::{OpenPlan, OpenUse};
use crate::model::buffer::BufferId;

const BUFFER: ArgSpec = ArgSpec::new(Source::Buffer, |e, _| {
    format!("Switch to buffer (default {}): ", e.buffers[&e.other_buffer()].name)
})
.check(existing_or_other);

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("find-file", "Open a file", NONE, |c| visit(c, false, false))
        .args(&[prompt::file(|_, _| "Find file: ".into())]),
    CommandSpec::new("find-file-read-only", "Open a file as read-only", NONE, |c| visit(c, true, false))
        .args(&[prompt::file(|_, _| "Find file read-only: ".into())]),
    CommandSpec::new("find-file-other-window", "Open a file in the other pane", NONE, |c| {
        visit(c, false, true)
    })
    .args(&[prompt::file(|_, _| "Find file in other window: ".into())]),
    CommandSpec::new("insert-file", "Insert a file at point", super::EDITS, |c| {
        let path = PathBuf::from(c.arg(0));
        c.editor.start_opening(OpenPlan { path, usage: OpenUse::Insert });
        Ok(())
    })
    .args(&[prompt::file(|_, _| "Insert file: ".into())]),
    CommandSpec::new("revert-buffer", "Read the file again from disk", NONE, |c| {
        if c.arg(0) == "n" {
            return Ok(());
        }
        let id = c.editor.view().buffer;
        let path =
            c.editor.buffer().path.clone().ok_or("Buffer does not seem to be associated with any file")?;
        c.editor.start_opening(OpenPlan { path, usage: OpenUse::Revert(id) });
        Ok(())
    })
    .args(&[prompt::yes_or_no(|e, _| format!("Discard changes to {}? (y or n) ", e.buffer().name))
        .needed(|e, _, _| e.buffer().is_modified())]),
    CommandSpec::new("save-buffer", "Save the current buffer", NONE, |c| {
        let id = c.editor.view().buffer;
        if c.editor.destination(id).is_some() && !c.editor.buffer().is_modified() {
            c.echo("(No changes need to be saved)");
            return Ok(());
        }
        let path = c.editor.destination(id).unwrap_or_else(|| PathBuf::from(c.arg(0)));
        c.editor.save(id, path, false);
        Ok(())
    })
    .args(&[SAVE_PATH]),
    CommandSpec::new("write-file", "Save the buffer under another name", NONE, |c| {
        let id = c.editor.view().buffer;
        c.editor.save(id, PathBuf::from(c.arg(0)), false);
        Ok(())
    })
    .args(&[prompt::file(|_, _| "Write file: ".into())]),
    CommandSpec::new(
        "overwrite-changed-file",
        "Save over a file that changed on disk",
        Traits::INTERNAL,
        |c| {
            match c.editor.conflicts.pop_front() {
                Some((id, path)) if c.arg(0) == "y" => c.editor.save(id, path, true),
                _ => c.echo("Not saved"),
            }
            Ok(())
        },
    )
    .args(&[prompt::yes_or_no(|e, _| {
        let path = e.conflicts.front().map(|(_, p)| p.display().to_string()).unwrap_or_default();
        format!("{path} already exists or has changed on disk; overwrite? (y or n) ")
    })]),
    CommandSpec::new("save-some-buffers", "Save the modified buffers", NONE, |c| {
        if c.arg(0) != "n" && c.editor.save_modified()? == 0 {
            c.echo("(No files need saving)");
        }
        Ok(())
    })
    .args(&[prompt::yes_or_no(|e, _| format!("Save {}? (y or n) ", modified_names(e)))
        .needed(|e, _, _| !e.modified().is_empty())]),
    CommandSpec::new("read-only-mode", "Toggle read-only mode", NONE, |c| {
        let buffer = c.doc().buffer;
        buffer.read_only = !buffer.read_only;
        let read_only = buffer.read_only;
        c.echo(if read_only { "Read-Only mode enabled" } else { "Read-Only mode disabled" });
        Ok(())
    }),
    CommandSpec::new("set-encoding", "Set the encoding used to save this buffer", NONE, |c| {
        let encoding = c.arg(0).to_owned();
        c.echo(format!("Encoding: {encoding}"));
        c.doc().buffer.encoding = encoding;
        Ok(())
    })
    .args(&[ArgSpec::new(Source::OneOf(ENCODINGS), |_, _| "Encoding: ".into())]),
    CommandSpec::new("set-line-terminator", "Set the line ending used to save this buffer", NONE, |c| {
        let ending =
            [LineEnding::Lf, LineEnding::CrLf, LineEnding::Cr].into_iter().find(|e| e.label() == c.arg(0));
        c.doc().buffer.line_ending = ending.ok_or("[No match]")?;
        Ok(())
    })
    .args(&[ArgSpec::new(Source::OneOf(&["LF", "CRLF", "CR"]), |_, _| "Line terminator: ".into())]),
    CommandSpec::new("switch-to-buffer", "Show another buffer", WINDOWS, |c| {
        let id = named(c, 0)?;
        c.editor.show_buffer(id);
        Ok(())
    })
    .args(&[BUFFER]),
    CommandSpec::new("switch-to-buffer-other-window", "Show a buffer in the other pane", WINDOWS, |c| {
        let id = named(c, 0)?;
        c.editor.select_other_window();
        c.editor.show_buffer(id);
        Ok(())
    })
    .args(&[BUFFER]),
    CommandSpec::new("kill-buffer", "Close a buffer", WINDOWS, |c| kill(c, false)).args(&[
        ArgSpec::new(Source::Buffer, |e, _| format!("Kill buffer (default {}): ", e.buffer().name)).check(
            |e, args, typed| {
                if typed.is_empty() { Ok(e.buffer().name.clone()) } else { existing_or_other(e, args, typed) }
            },
        ),
        prompt::yes_or_no(|_, args| format!("Buffer {} modified; kill anyway? (y or n) ", args[0]))
            .needed(|e, _, args| e.buffer_named(&args[0]).is_some_and(|b| e.buffers[&b].is_modified())),
    ]),
    CommandSpec::new("kill-buffer-and-window", "Close the buffer and its pane", WINDOWS, |c| kill(c, true))
        .args(&[
            ArgSpec::new(Source::Buffer, |_, _| String::new()).needed(|_, _, _| false),
            prompt::yes_or_no(|e, _| format!("Buffer {} modified; kill anyway? (y or n) ", e.buffer().name))
                .needed(|e, _, _| e.buffer().is_modified()),
        ]),
    CommandSpec::new("quit", "Exit the application", NONE, |c| {
        if c.arg(0) == "y" {
            c.editor.save_modified()?;
        }
        c.editor.quitting = true;
        Ok(())
    })
    .args(&[prompt::yes_or_no(|e, _| {
        format!("Save {} before exiting? (y: save, n: discard, C-g: stay) ", modified_names(e))
    })
    .needed(|e, _, _| !e.modified().is_empty())]),
];

/// ファイルのあるバッファなら尋ねずにそのパスを使う。
const SAVE_PATH: ArgSpec = prompt::file(|_, _| "File to save in: ".into())
    .needed(|e, _, _| e.destination(e.view().buffer).is_none());

fn modified_names(e: &Editor) -> String {
    let names: Vec<_> = e.modified().iter().map(|id| e.buffers[id].name.clone()).collect();
    names.join(", ")
}

fn existing_or_other(e: &Editor, _: &[String], typed: String) -> Result<String, String> {
    let name = if typed.is_empty() { e.buffers[&e.other_buffer()].name.clone() } else { typed };
    if e.buffer_named(&name).is_some() {
        return Ok(name);
    }
    crate::input::completion::resolve(e.buffers.values().map(|b| b.name.as_str()), &name)
        .map(str::to_owned)
        .map_err(str::to_owned)
}

fn named(c: &Context<'_>, n: usize) -> Result<BufferId, String> {
    c.editor.buffer_named(c.arg(n)).ok_or(format!("No buffer named {}", c.arg(n)))
}

fn visit(c: &mut Context<'_>, read_only: bool, other_window: bool) -> CommandResult {
    let path = PathBuf::from(c.arg(0));
    c.editor.start_opening(OpenPlan { path, usage: OpenUse::Visit { read_only, other_window } });
    Ok(())
}

fn kill(c: &mut Context<'_>, and_window: bool) -> CommandResult {
    let id = if and_window { c.editor.view().buffer } else { named(c, 0)? };
    if c.arg(1) == "n" {
        return Ok(());
    }
    c.editor.remove_buffer(id);
    if and_window {
        let active = c.editor.windows.active();
        c.editor.windows.delete(active);
    }
    Ok(())
}
