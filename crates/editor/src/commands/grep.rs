//! フォルダの下のファイルから探す。届いた分から `*grep*` に並べる。

use std::path::Path;

use text::{Pattern, Text};

use super::listing::{LISTS, step_to_item};
use super::{INTERNAL, NONE, prompt};
use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source};
use crate::display::face::Face;
use crate::editor::Editor;
use crate::event::{Effect, FileMatches, GrepQuery, Request, SearchEnd, SearchSummary, Task};
use crate::files::Spot;
use crate::input::keymap::Layer;
use crate::model::buffer::BufferId;
use crate::model::listing::{Page, Target};
use crate::paths;

const TITLE: &str = "*grep*";
const NAMES: &str = "grep-files";

#[derive(Debug)]
pub(crate) struct Grep {
    request: Request,
    query: GrepQuery,
    buffer: BufferId,
    is_running: bool,
}

const ARGS: &[ArgSpec] = &[
    ArgSpec::new(Source::Text("grep"), |ask| {
        if ask.prefix.is_some() { "Search for string: ".into() } else { "Search for: ".into() }
    })
    .initial(|ask| words_here(ask.editor))
    .check(|ask, typed| {
        if typed.is_empty() {
            return Err("Empty search pattern".into());
        }
        if ask.prefix.is_none() {
            Pattern::regexp(&typed, false).map_err(|e| e.to_string())?;
        }
        Ok(typed)
    }),
    ArgSpec::new(Source::Text(NAMES), |ask| {
        format!("Search for \"{}\" in files matching wildcard: ", ask.args[0])
    })
    .initial(names_here),
    prompt::directory(|_| "In directory: ".into()),
    prompt::yes_or_no(|ask| format!("Save {}? (y or n) ", ask.editor.modified_names()))
        .needed(|ask| !ask.editor.modified().is_empty()),
];

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("grep", "Search the files under a folder for a regexp", LISTS, grep).args(ARGS),
    CommandSpec::new("rgrep", "Search the files under a folder for a regexp", LISTS, grep).args(ARGS),
    CommandSpec::new("grep-rerun", "Run the last search of files again", LISTS, |c| {
        let last = c.editor.grep.as_ref().ok_or("No grep to run again")?;
        let query = last.query.clone();
        search(c, query);
        Ok(())
    }),
    CommandSpec::new("kill-grep", "Stop the running search of files", NONE, |c| {
        let running = c.editor.grep.as_ref().filter(|g| g.is_running);
        let request = running.ok_or("No grep process running")?.request;
        c.editor.effects.push(Effect::Cancel(request));
        Ok(())
    }),
    CommandSpec::new("grep-next-file", "Move to the first match of the next file", INTERNAL, |c| {
        other_file(c, 1)
    }),
    CommandSpec::new("grep-previous-file", "Move to the last match of the previous file", INTERNAL, |c| {
        other_file(c, -1)
    }),
];

/// 選んでいる 1 行の文字か、カーソルの所の名前。
fn words_here(editor: &Editor) -> String {
    let text = editor.buffer().text();
    let view = editor.view();
    let selected = view.region(text).filter(|_| !view.is_rectangle()).map(|r| text.slice(r));
    match selected {
        Some(s) if !s.is_empty() && !s.contains('\n') => s.into_owned(),
        _ => symbol_at(text, view.cursor),
    }
}

fn symbol_at(text: &Text, at: usize) -> String {
    let line = text.line_range(text.line_of(at));
    let is_symbol = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let before = text.slice(line.start..at);
    let after = text.slice(at..line.end);
    let start = before.trim_end_matches(is_symbol).len();
    let end = after.len() - after.trim_start_matches(is_symbol).len();
    before[start..].to_owned() + &after[..end]
}

/// 今のファイルと同じ拡張子。無ければ前に打ったもの。
fn names_here(ask: &Ask<'_>) -> String {
    let extension = ask.editor.buffer().path.as_deref().and_then(Path::extension);
    match extension {
        Some(extension) => format!("*.{}", extension.to_string_lossy()),
        None => ask.editor.history.get(NAMES).and_then(|h| h.first()).cloned().unwrap_or("*".into()),
    }
}

fn grep(c: &mut Context<'_>) -> CommandResult {
    if c.args.get(3).is_some_and(|answer| answer == "y") {
        c.editor.save_modified()?;
    }
    let query = GrepQuery {
        pattern: c.arg(0).to_owned(),
        literal: c.prefix.is_some(),
        case_sensitive: c.editor.options.case_sensitive_search,
        files: c.arg(1).trim().to_owned(),
        dir: c.arg(2).into(),
    };
    search(c, query);
    Ok(())
}

fn search(c: &mut Context<'_>, query: GrepQuery) {
    if let Some(old) = c.editor.grep.take().filter(|g| g.is_running) {
        c.editor.effects.push(Effect::Cancel(old.request));
    }
    let mut page = Page::default();
    let dir = paths::dir_label(&query.dir);
    page.line(&format!("-*- mode: grep; default-directory: {dir} -*-"), [], None);
    page.line("", [], None);
    let kind = if query.literal { "string" } else { "regexp" };
    let is_sensitive = text::is_case_sensitive(&query.pattern, query.case_sensitive);
    let case = if is_sensitive { "case sensitive" } else { "ignoring case" };
    let files = if query.files.is_empty() { "*" } else { &query.files };
    let title = format!("grep \"{}\" ({files}, {kind}, {case})", query.pattern);
    page.line(&title, [(0..title.len(), Face::Heading)], None);
    let buffer = c.editor.show_listing(TITLE, Layer::Grep, page);
    c.editor.results = Some(buffer);
    let request = c.editor.start(Task::Grep(query.clone()));
    c.editor.grep = Some(Grep { request, query, buffer, is_running: true });
    c.echo("Searching…");
}

fn other_file(c: &mut Context<'_>, direction: i64) -> CommandResult {
    step_to_item(c, direction, |from, to| match (from, to) {
        (Target::File { path: a, .. }, Target::File { path: b, .. }) => a != b,
        _ => false,
    })
}

impl Editor {
    /// 裏の仕事を頼む。
    pub(crate) fn start(&mut self, task: Task) -> Request {
        let request = self.request();
        self.effects.push(Effect::Start(request, task));
        request
    }

    /// 今の検索の一覧。もう無ければ、検索も止める。
    fn grep_buffer(&mut self, request: Request) -> Option<BufferId> {
        let grep = self.grep.as_ref().filter(|g| g.request == request)?;
        if self.buffers.contains_key(&grep.buffer) {
            return Some(grep.buffer);
        }
        self.grep = None;
        self.effects.push(Effect::Cancel(request));
        None
    }

    pub(crate) fn matches_found(&mut self, request: Request, files: Vec<FileMatches>) {
        let Some(buffer) = self.grep_buffer(request) else { return };
        let mut page = Page::default();
        for file in files {
            let encoding = match file.encoding.as_str() {
                constants::files::UTF8 => String::new(),
                other => format!(" [{other}]"),
            };
            for line in file.lines {
                let number = (line.line + 1).to_string();
                let head = format!("{}{encoding}:{number}:", file.name);
                let shown = line.found.iter().filter(|m| line.text.get(m.start..m.end).is_some());
                let mut spans = vec![(0..file.name.len(), Face::Function)];
                spans.push((head.len() - 1 - number.len()..head.len() - 1, Face::Number));
                spans.extend(shown.map(|m| (head.len() + m.start..head.len() + m.end, Face::Match)));
                let spot = line.found.first().map(|m| Spot::Line(line.line, m.clone()));
                let rest = if line.is_cut { "…" } else { "" };
                let target = Target::File { path: file.path.clone(), spot };
                page.line(&format!("{head}{}{rest}", line.text), spans, Some(target));
            }
        }
        self.extend_listing(buffer, page);
    }

    pub(crate) fn searched(&mut self, request: Request, summary: &SearchSummary) {
        let Some(buffer) = self.grep_buffer(request) else { return };
        if let Some(grep) = &mut self.grep {
            grep.is_running = false;
        }
        let echo = ending(summary);
        let mut page = Page::default();
        page.line("", [], None);
        page.line(&format!("{echo}{}", details(summary)), [], None);
        self.extend_listing(buffer, page);
        self.echo(echo);
    }
}

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn ending(summary: &SearchSummary) -> String {
    let matches = counted(summary.matches, "match", "matches");
    match &summary.end {
        SearchEnd::Failed(reason) => format!("Grep exited abnormally: {reason}"),
        SearchEnd::Killed => "Grep killed".into(),
        SearchEnd::Limit => format!("Grep stopped at the limit with {matches}"),
        SearchEnd::Finished if summary.matches == 0 => "Grep finished with no matches found".into(),
        SearchEnd::Finished => format!("Grep finished with {matches} found"),
    }
}

fn details(summary: &SearchSummary) -> String {
    let parts = [
        (summary.files, "file", "files", ""),
        (summary.binary, "binary file", "binary files", " skipped"),
        (summary.too_large, "too large", "too large", ""),
        (summary.links, "link", "links", " not followed"),
        (summary.unreadable, "unreadable", "unreadable", ""),
    ];
    let parts = parts.iter().filter(|(n, ..)| *n > 0);
    let parts: Vec<_> = parts.map(|(n, one, many, end)| counted(*n, one, many) + end).collect();
    if parts.is_empty() { String::new() } else { format!(" ({})", parts.join(", ")) }
}
