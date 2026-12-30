//! 最近のファイルとブックマーク。

use std::path::{Path, PathBuf};

use style::Face;

use crate::command::{Accepts, ArgSpec, Ask, Candidate, CommandSpec, Context, Picker, Source};
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::commands::{INTERNAL, NONE, TEXT};
use crate::input::completion;
use crate::input::keymap::Layer;
use crate::model::listing::{More, Page, Target};
use crate::outside::environment::Environment;
use crate::outside::files::{OpenPlan, OpenUse, Pane};
use crate::outside::paths;
use crate::window::windows::Edge;

pub(in crate::commands) const LAYER: Layer = Layer("file-panel");

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("recentf-open-files", "Open a recent file", TEXT, |c| {
        let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
        c.editor.start_opening(OpenPlan { path: PathBuf::from(c.arg(0)), usage });
        Ok(())
    })
    .requires(|e| if e.memory.recent.is_empty() { Err("No recent files".into()) } else { Ok(()) })
    .args(&[ArgSpec::new(Source::Pick(&RECENT_FILE), |_| "Recent files: ".into())]),
    CommandSpec::new("bookmark-set", "Bookmark the file of this buffer", TEXT, |c| {
        let path = visited(c)?;
        if c.editor.is_bookmarked(&path) {
            c.echo(format!("Already bookmarked: {}", path.display()));
        } else {
            mark(c, &path, true);
        }
        Ok(())
    }),
    CommandSpec::new("bookmark-toggle", "Add or remove a bookmark for the file of this buffer", TEXT, |c| {
        let path = visited(c)?;
        let on = !c.editor.is_bookmarked(&path);
        mark(c, &path, on);
        Ok(())
    }),
    CommandSpec::new("bookmark-bmenu-list", "Show or hide the bookmarked files", NONE, |c| {
        panel::toggle(c, &BOOKMARKS)
    }),
    CommandSpec::new("browse-bookmarks", "Show or hide the bookmarked files", NONE, |c| {
        panel::toggle(c, &BOOKMARKS)
    }),
    CommandSpec::new("browse-recent-files", "Show or hide the recent files", NONE, |c| {
        panel::toggle(c, &RECENT)
    }),
    CommandSpec::new("panel-toggle-bookmark", "Add or remove a bookmark for this file", INTERNAL, |c| {
        let Some(Target::File { path, .. }) = c.subject.clone() else {
            return Err("No file here".into());
        };
        let on = !c.editor.is_bookmarked(&path);
        mark(c, &path, on);
        Ok(())
    }),
];

pub(in crate::commands) const BOOKMARKS: PanelSpec = PanelSpec {
    name: "bookmarks",
    title: "Bookmarks",
    edge: Edge::Left,
    body: Body::List(ListSpec {
        layer: Some(LAYER),
        stamp: |e| vec![e.memory.version],
        build: |e| files(&e.memory.bookmarks, "No bookmarks yet (C-x r m to add one)", &e.env),
        follow: panel::STAYS,
    }),
};

pub(in crate::commands) const RECENT: PanelSpec = PanelSpec {
    name: "recent-files",
    title: "Recent Files",
    edge: Edge::Left,
    body: Body::List(ListSpec {
        layer: Some(LAYER),
        stamp: |e| vec![e.memory.version],
        build: |e| files(&e.memory.recent, "No recent files", &e.env),
        follow: panel::STAYS,
    }),
};

fn files(paths: &[String], none: &str, env: &Environment) -> Page {
    let mut page = Page::default();
    for path in paths.iter().map(PathBuf::from) {
        let name = paths::name_of(&path);
        let text = format!("{name}  {}", paths::short(path.parent().unwrap_or(&path), env));
        let more = More { hint: paths::abbreviate(&path, env), ..More::default() };
        let spans = [(name.len()..text.len(), Face::Comment)];
        page.node(&text, spans, Target::File { path, spot: None }, more);
    }
    page.or_note(none)
}

const RECENT_FILE: Picker = Picker {
    history: "",
    candidates: |ask: &Ask<'_>, typed| {
        let recent = ask.editor.memory.recent.iter().map(String::as_str);
        completion::narrow(recent, typed, ask.editor.settings().case_sensitive_search)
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
