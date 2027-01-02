use std::path::PathBuf;

use text::LineEnding;

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source, Traits};
use crate::commands::prompt;
use crate::commands::{LAYOUT, NONE, TEXT};
use crate::editor::Editor;
use crate::environment::paths;
use crate::model::buffer::BufferId;
use crate::model::doc::Point;
use crate::model::undo::EditKind;
use crate::outside::files::{OpenPlan, OpenUse, Pane, Saves};
use crate::window::layout::Axis;

const BUFFER: ArgSpec = ArgSpec::new(prompt::BUFFER, |ask| {
    format!("Switch to buffer (default {}): ", ask.editor.buffers[ask.editor.other_buffer()].name)
})
.check(existing_or_other);

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("find-file", "Open a file", TEXT, |c| visit(c, false, Pane::Here))
        .args(&[prompt::file(|_| "Find file: ".into())]),
    CommandSpec::new("find-file-read-only", "Open a file as read-only", TEXT, |c| visit(c, true, Pane::Here))
        .args(&[prompt::file(|_| "Find file read-only: ".into())]),
    CommandSpec::new("find-file-other-window", "Open a file in the other pane", TEXT, |c| {
        visit(c, false, Pane::Other)
    })
    .args(&[prompt::file(|_| "Find file in other window: ".into())]),
    CommandSpec::new("insert-file", "Insert a file at point", crate::commands::EDITS, |c| {
        let path = PathBuf::from(c.arg(0));
        let doc = c.editor.pane();
        let at = doc.buffer.marker(doc.view.cursor());
        let usage = OpenUse::Insert(doc.view.buffer, at);
        c.editor.start_opening(OpenPlan { path, usage });
        Ok(())
    })
    .args(&[prompt::file(|_| "Insert file: ".into())]),
    CommandSpec::new(
        "insert-buffer",
        "Insert the text of another buffer at point",
        crate::commands::EDITS,
        |c| {
            let other = named(c, 0)?;
            let content = c.editor.buffers[other].text().to_string();
            let mut doc = c.doc();
            let at = doc.cursor();
            doc.edit(&[(at..at, &content)], EditKind::Paste, Point::Before);
            doc.view.push_mark(at + content.len());
            Ok(())
        },
    )
    .args(&[ArgSpec::new(prompt::BUFFER, |ask| {
        format!("Insert buffer (default {}): ", ask.editor.buffers[ask.editor.other_buffer()].name)
    })
    .check(existing_or_other)]),
    CommandSpec::new("rename-visited-file", "Rename the file of this buffer", TEXT, |c| {
        let id = c.editor.view().buffer;
        let from = c.editor.destination(id).ok_or(NO_FILE)?;
        let to = PathBuf::from(c.arg(0));
        if from == to {
            return Err("File name unchanged".into());
        }
        c.editor.rename(from, to, false)
    })
    .requires(|e| e.buffer().path.as_ref().map(|_| ()).ok_or(NO_FILE.into()))
    .args(&[RENAME_TO]),
    CommandSpec::new("revert-buffer", "Read the file again from disk", TEXT, |c| {
        if c.arg(0) == "n" {
            return Ok(());
        }
        let id = c.editor.view().buffer;
        let path =
            c.editor.buffer().path.clone().ok_or("Buffer does not seem to be associated with any file")?;
        c.editor.start_opening(OpenPlan { path, usage: OpenUse::Revert(id) });
        Ok(())
    })
    .args(&[prompt::yes_or_no(|ask| format!("Discard changes to {}? (y or n) ", ask.editor.buffer().name))
        .needed(|ask| ask.editor.buffer().is_modified())]),
    CommandSpec::new("save-buffer", "Save the current buffer", TEXT, |c| {
        let id = c.editor.view().buffer;
        if c.editor.destination(id).is_some() && !c.editor.buffer().is_modified() {
            c.echo("(No changes need to be saved)");
            return Ok(());
        }
        if c.arg(1) == "n" {
            return Ok(());
        }
        let path = c.editor.destination(id).unwrap_or_else(|| PathBuf::from(c.arg(0)));
        c.editor.save(id, path, Saves::Asked)
    })
    .args(&[SAVE_PATH, END_SHELL]),
    CommandSpec::new("write-file", "Save the buffer under another name", TEXT, |c| {
        if c.arg(1) == "n" {
            return Ok(());
        }
        let id = c.editor.view().buffer;
        c.editor.save(id, PathBuf::from(c.arg(0)), Saves::Asked)
    })
    .args(&[prompt::new_file(|_| "Write file: ".into()), END_SHELL]),
    CommandSpec::new(
        "overwrite-changed-file",
        "Write over a file that is already there",
        Traits::INTERNAL,
        |c| match c.editor.take_conflict() {
            Some(asked) if c.arg(0) == "y" => (asked.overwrite)(c.editor, asked.buffer, asked.path),
            _ => {
                c.echo("Not saved");
                Ok(())
            }
        },
    )
    .args(&[prompt::yes_or_no(|ask| {
        let path = ask.editor.files.conflict().map(|p| p.display().to_string()).unwrap_or_default();
        format!("{path} already exists or has changed on disk; overwrite? (y or n) ")
    })])
    .aborted(|e| _ = e.take_conflict()),
    CommandSpec::new("save-some-buffers", "Save the modified buffers", TEXT, |c| {
        if c.arg(0) != "n" && c.editor.save_modified()? == 0 {
            c.echo("(No files need saving)");
        }
        Ok(())
    })
    .args(&[prompt::yes_or_no(|ask| format!("Save {}? (y or n) ", ask.editor.modified_names()))
        .needed(|ask| !ask.editor.modified().is_empty())]),
    CommandSpec::new("read-only-mode", "Toggle read-only mode", TEXT, |c| {
        // 文字のキーが操作になっているので、書き換えられるようにしても打てない
        if c.editor.buffer().is_driven_by_keys() {
            return Err("Not available in a list".into());
        }
        let buffer = c.doc().buffer;
        buffer.read_only = !buffer.read_only;
        let read_only = buffer.read_only;
        c.echo(if read_only { "Read-Only mode enabled" } else { "Read-Only mode disabled" });
        Ok(())
    }),
    CommandSpec::new("set-encoding", "Set the encoding used to save this buffer", TEXT, |c| {
        let encoding = c.arg(0).to_owned();
        c.echo(format!("Encoding: {encoding}"));
        c.doc().buffer.encoding = encoding;
        Ok(())
    })
    .args(&[ArgSpec::new(prompt::ENCODING, |_| "Encoding: ".into()).latin()]),
    CommandSpec::new("get-encoding", "Show the encoding used to save this buffer", TEXT, |c| {
        c.echo(format!("Encoding: {}", c.editor.buffer().encoding));
        Ok(())
    }),
    CommandSpec::new("get-line-terminator", "Show the line ending used to save this buffer", TEXT, |c| {
        c.echo(format!("Line terminator: {}", c.editor.buffer().line_ending.label()));
        Ok(())
    }),
    CommandSpec::new("set-line-terminator", "Set the line ending used to save this buffer", TEXT, |c| {
        let ending =
            [LineEnding::Lf, LineEnding::CrLf, LineEnding::Cr].into_iter().find(|e| e.label() == c.arg(0));
        c.doc().buffer.line_ending = ending.ok_or("[No match]")?;
        Ok(())
    })
    .args(&[ArgSpec::new(prompt::one_of!(["LF", "CRLF", "CR"]), |_| "Line terminator: ".into()).latin()]),
    CommandSpec::new("switch-to-buffer", "Show another buffer", LAYOUT, |c| {
        let id = named(c, 0)?;
        c.editor.show_buffer(id);
        Ok(())
    })
    .args(&[BUFFER]),
    CommandSpec::new("scratch-buffer", "Show the *scratch* buffer", LAYOUT, |c| {
        let id = c.editor.scratch();
        c.editor.show_buffer(id);
        Ok(())
    }),
    CommandSpec::new("switch-to-buffer-other-window", "Show a buffer in the other pane", LAYOUT, |c| {
        let id = named(c, 0)?;
        c.editor.select_other_window(Axis::Row);
        c.editor.show_buffer(id);
        Ok(())
    })
    .args(&[BUFFER]),
    CommandSpec::new("kill-buffer", "Close a buffer", LAYOUT, |c| kill(c, false)).args(&[
        ArgSpec::new(prompt::BUFFER, |ask| format!("Kill buffer (default {}): ", ask.editor.buffer().name))
            .check(|ask, typed| {
                if typed.is_empty() {
                    Ok(ask.editor.buffer().name.clone())
                } else {
                    existing_or_other(ask, typed)
                }
            }),
        KILL_ANYWAY,
    ]),
    CommandSpec::new("kill-buffer-and-window", "Close the buffer and its pane", LAYOUT, |c| kill(c, true))
        .args(&[ArgSpec::new(prompt::BUFFER, |_| String::new()).needed(|_| false), KILL_ANYWAY]),
    CommandSpec::new(
        "quit",
        "Exit the application, or hide its window if it runs in the background",
        NONE,
        |c| {
            if c.editor.hides_window() {
                c.editor.hide();
                return Ok(());
            }
            exit(c)
        },
    )
    .args(&[
        SAVE_FIRST.needed(|ask| !ask.editor.hides_window() && has_changes(ask)),
        STOP_FIRST.needed(|ask| !ask.editor.hides_window() && has_work(ask)),
    ]),
    CommandSpec::new(
        "save-buffers-kill-emacs",
        "Exit the application, even if it runs in the background",
        NONE,
        exit,
    )
    .args(&[SAVE_FIRST.needed(has_changes), STOP_FIRST.needed(has_work)]),
];

/// 閉じると失うものがあるときに尋ねる。
const KILL_ANYWAY: ArgSpec = prompt::yes_or_no(|ask| {
    let id = doomed(ask);
    let name = id.and_then(|id| ask.editor.buffer_of(id)).map_or("", |buffer| &buffer.name);
    let why = id.and_then(|id| ask.editor.loss_of(id)).unwrap_or_default();
    format!("Buffer {name} {why} (y or n) ")
})
.needed(|ask| doomed(ask).is_some_and(|id| ask.editor.loss_of(id).is_some()));

/// 閉じようとしているバッファ。名前を尋ねていなければ、今のもの。
fn doomed(ask: &Ask<'_>) -> Option<BufferId> {
    match ask.args.first() {
        Some(name) if !name.is_empty() => ask.editor.buffers.named(name),
        _ => Some(ask.editor.view().buffer),
    }
}

const SAVE_FIRST: ArgSpec = prompt::yes_or_no(|ask| {
    format!("Save {} before exiting? (y: save, n: discard, C-g: stay) ", ask.editor.modified_names())
});

fn has_changes(ask: &Ask<'_>) -> bool {
    ask.editor.has_unsaved()
}

/// 終えると、途中で止まる仕事がある。
const STOP_FIRST: ArgSpec = prompt::yes_or_no(|ask| match &ask.editor.features.unfinished()[..] {
    [one] => format!("{one} is still working: stop it and exit? (y or n) "),
    all => format!("{} conversations are still working: stop them and exit? (y or n) ", all.len()),
});

fn has_work(ask: &Ask<'_>) -> bool {
    !ask.editor.features.unfinished().is_empty()
}

fn exit(c: &mut Context<'_>) -> CommandResult {
    if c.arg(1) == "n" {
        return Ok(());
    }
    let discards = c.arg(0) == "n";
    if !discards {
        c.editor.save_modified()?;
    }
    c.editor.quit(discards);
    Ok(())
}

const NO_FILE: &str = "Buffer is not visiting a file";

/// 新しい名前。区切りで終えると、そのフォルダへ同じ名前で移す。
const RENAME_TO: ArgSpec = ArgSpec::new(Source::File, |_| "Rename visited file to: ".into())
    .initial(|ask| ask.editor.buffer().path.iter().map(|p| p.display().to_string()).collect())
    .check(|ask, typed| {
        let e = ask.editor;
        if typed.trim().is_empty() {
            return Err("Type a file name".into());
        }
        let mut to = paths::resolve(&typed, &e.base_dir(), &e.env);
        if typed.ends_with(std::path::is_separator) {
            to.extend(e.buffer().path.as_deref().and_then(std::path::Path::file_name));
        }
        paths::named(&to)
    });

/// 書き出すと、ただのファイルになる。動いているシェルは、続きを書く所を失う。
pub(super) const END_SHELL: ArgSpec = prompt::yes_or_no(|ask| {
    format!(
        "Buffer {} has a running process; kill it and write the file? (y or n) ",
        ask.editor.buffer().name
    )
})
.needed(|ask| ask.editor.runs_shell(ask.editor.view().buffer));

/// ファイルのあるバッファなら尋ねずにそのパスを使う。
const SAVE_PATH: ArgSpec = prompt::new_file(|_| "File to save in: ".into())
    .needed(|ask| ask.editor.destination(ask.editor.view().buffer).is_none());

fn existing_or_other(ask: &Ask<'_>, typed: String) -> Result<String, String> {
    let e = ask.editor;
    let name = if typed.is_empty() { e.buffers[e.other_buffer()].name.clone() } else { typed };
    if e.buffers.named(&name).is_some() {
        return Ok(name);
    }
    crate::input::prompt::completion::resolve(e.buffers.iter().map(|(_, b)| b.name.as_str()), &name)
        .map(str::to_owned)
        .map_err(str::to_owned)
}

fn named(c: &Context<'_>, n: usize) -> Result<BufferId, String> {
    c.editor.buffers.named(c.arg(n)).ok_or(format!("No buffer named {}", c.arg(n)))
}

fn visit(c: &mut Context<'_>, read_only: bool, pane: Pane) -> CommandResult {
    let path = PathBuf::from(c.arg(0));
    c.editor.start_opening(OpenPlan { path, usage: OpenUse::Visit { read_only, pane, spot: None } });
    Ok(())
}

fn kill(c: &mut Context<'_>, and_window: bool) -> CommandResult {
    let id = if and_window { c.editor.view().buffer } else { named(c, 0)? };
    if c.arg(1) == "n" {
        return Ok(());
    }
    c.editor.remove_buffer(id);
    if and_window {
        let active = c.editor.windows.target();
        c.editor.windows.delete(active);
    }
    Ok(())
}

impl Editor {
    /// 閉じると失うものがあれば、そのわけと問い。
    fn loss_of(&self, id: BufferId) -> Option<&'static str> {
        if self.buffer_of(id)?.is_modified() {
            return Some("modified; kill anyway?");
        }
        self.runs_shell(id).then_some("has a running process; kill it?")
    }

    /// 閉じても終えず、隠すだけか。出す方法の無い OS では、終える。
    fn hides_window(&self) -> bool {
        self.settings().close_to_tray && self.env.has_tray
    }
}
