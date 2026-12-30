//! 最近のファイルとブックマーク。

use std::path::{Path, PathBuf};

use super::listing::{LISTS, item_here};
use super::{INTERNAL, NONE};
use crate::command::{Accepts, ArgSpec, Ask, Candidate, CommandResult, CommandSpec, Context, Picker, Source};
use crate::display::face::Face;
use crate::files::{OpenPlan, OpenUse, Pane};
use crate::input::completion;
use crate::input::keymap::Layer;
use crate::model::listing::{Page, Target};

pub(super) const LAYER: Layer = Layer("bookmarks");

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("recentf-open-files", "Open a recent file", NONE, |c| {
        let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
        c.editor.start_opening(OpenPlan { path: PathBuf::from(c.arg(0)), usage });
        Ok(())
    })
    .requires(|e| if e.memory.recent.is_empty() { Err("No recent files".into()) } else { Ok(()) })
    .args(&[ArgSpec::new(Source::Pick(&RECENT), |_| "Recent files: ".into())]),
    CommandSpec::new("bookmark-set", "Bookmark the file of this buffer", NONE, |c| {
        let path = visited(c)?;
        if c.editor.is_bookmarked(&path) {
            c.echo(format!("Already bookmarked: {}", path.display()));
        } else {
            mark(c, &path, true);
        }
        Ok(())
    }),
    CommandSpec::new("bookmark-toggle", "Add or remove a bookmark for the file of this buffer", NONE, |c| {
        let path = visited(c)?;
        let on = !c.editor.is_bookmarked(&path);
        mark(c, &path, on);
        Ok(())
    }),
    CommandSpec::new("bookmark-bmenu-list", "List the bookmarked files", LISTS, list),
    CommandSpec::new("browse-bookmarks", "List the bookmarked files", LISTS, list),
    CommandSpec::new("bookmark-bmenu-delete", "Remove the bookmark on this line", INTERNAL, |c| {
        let Some(Target::File { path, .. }) = item_here(c.editor) else {
            return Err("No bookmark here".into());
        };
        let line = c.editor.buffer().text().line_of(c.editor.view().cursor);
        mark(c, &path, false);
        let message = c.editor.message().map(str::to_owned);
        if c.editor.memory.bookmarks.is_empty() {
            c.editor.show_listing(TITLE, LAYER, Page::default());
        } else {
            list(c)?;
        }
        let mut doc = c.doc();
        let at = doc.text().line_start(line.min(doc.text().line_count() - 1));
        doc.set_cursor(at);
        c.editor.notes.echo = message;
        Ok(())
    }),
];

const TITLE: &str = "*Bookmark List*";

const RECENT: Picker = Picker {
    history: "",
    candidates: |ask: &Ask<'_>, typed| {
        let recent = ask.editor.memory.recent.iter().map(String::as_str);
        completion::narrow(recent, typed, ask.editor.options.case_sensitive_search)
            .map(Candidate::from)
            .collect()
    },
    accepts: Accepts::Selected,
    select: |_, _, _| Some(0),
};

fn visited(c: &Context<'_>) -> Result<PathBuf, String> {
    c.editor.buffer().path.clone().ok_or("Buffer is not visiting a file".into())
}

fn mark(c: &mut Context<'_>, path: &Path, on: bool) {
    c.editor.set_bookmark(path, on);
    c.echo(format!("Bookmark {}: {}", if on { "set" } else { "removed" }, path.display()));
}

fn list(c: &mut Context<'_>) -> CommandResult {
    if c.editor.memory.bookmarks.is_empty() {
        return Err("No bookmarks yet (C-x r m to add one)".into());
    }
    let mut page = Page::default();
    for bookmark in &c.editor.memory.bookmarks {
        let path = PathBuf::from(bookmark);
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        page.line(
            &format!("{name}  {bookmark}"),
            [(0..name.len(), Face::Function)],
            Some(Target::File { path, spot: None }),
        );
    }
    c.editor.show_listing(TITLE, LAYER, page);
    Ok(())
}
