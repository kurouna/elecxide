//! フォルダの下のファイルから探す。届いた分から `*grep*` に並べる。

use std::path::Path;
use std::rc::Rc;

use constants::files::UTF8;
use style::Face;
use text::{Pattern, Text};

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source, counted};
use crate::commands::lists::listing::{LISTS, step_to_item};
use crate::commands::prompt;
use crate::commands::{INTERNAL, NONE};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{
    Effect, FileMatches, GrepQuery, MatchedLine, Reply, Request, SearchEnd, SearchSummary, Task,
};
use crate::model::buffer::BufferId;
use crate::model::layer::Layer;
use crate::model::listing::Spot;
use crate::model::listing::{Page, Target};
use crate::model::marks::found::FoundLine;
use crate::search::sweep::Found;

const TITLE: &str = "*grep*";
const NAMES: &str = "grep-files";

pub(in crate::commands) const LAYER: Layer = Layer("grep");

/// 最後の検索。
#[derive(Debug, Default)]
pub(crate) struct Grep(Option<Search>);

#[derive(Debug)]
struct Search {
    request: Request,
    query: GrepQuery,
    /// 結果を並べたバッファ。
    list: BufferId,
    /// 並べた行。置き換えるときに、今の本文と突き合わせる。
    found: Vec<Found>,
}

impl Grep {
    /// 結果を並べたバッファが消えた。同じ検索は、まだやり直せる。
    pub fn forget(&mut self, id: BufferId) {
        self.0.iter_mut().filter(|s| s.list == id).for_each(|s| s.found = Vec::new());
    }

    pub(in crate::commands) fn query(&self) -> Option<&GrepQuery> {
        self.0.as_ref().map(|s| &s.query)
    }

    /// 並べた行。`next-error` と同じく、一覧の外からも使える。
    pub fn found(&self) -> &[Found] {
        self.0.as_ref().map_or(&[], |s| &s.found)
    }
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

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("grep", "Search the files under a folder for a regexp", LISTS, grep).args(ARGS),
    CommandSpec::new("rgrep", "Search the files under a folder for a regexp", LISTS, grep).args(ARGS),
    CommandSpec::new("grep-rerun", "Run the last search of files again", LISTS, |c| {
        let query = c.editor.features.grep.query().cloned().ok_or("No grep to run again")?;
        search(c, query);
        Ok(())
    }),
    CommandSpec::new("kill-grep", "Stop the running search of files", NONE, |c| {
        let running = running(c.editor).ok_or("No grep process running")?;
        // 途中までのまとめが届くよう、返事は待つ
        c.editor.effects.push(Effect::Cancel(running));
        Ok(())
    }),
    CommandSpec::new("grep-next-file", "Move to the first match of the next file", INTERNAL, |c| {
        other_file(c, 1)
    }),
    CommandSpec::new("grep-previous-file", "Move to the last match of the previous file", INTERNAL, |c| {
        other_file(c, -1)
    }),
];

pub(super) fn running(editor: &Editor) -> Option<Request> {
    let request = editor.features.grep.0.as_ref()?.request;
    Some(request).filter(|r| editor.jobs.is_running(*r))
}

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
        None => ask.editor.prompts.get(NAMES, 0).unwrap_or("*").to_owned(),
    }
}

fn grep(c: &mut Context<'_>) -> CommandResult {
    if c.args.get(3).is_some_and(|answer| answer == "y") {
        c.editor.save_modified()?;
    }
    let query = GrepQuery {
        pattern: c.arg(0).to_owned(),
        literal: c.prefix.is_some(),
        case_sensitive: c.editor.settings().case_sensitive_search,
        files: c.arg(1).trim().to_owned(),
        dir: c.arg(2).into(),
    };
    search(c, query);
    Ok(())
}

fn search(c: &mut Context<'_>, query: GrepQuery) {
    if let Some(old) = running(c.editor) {
        c.editor.cancel(old);
    }
    let mut page = Page::results();
    let dir = paths::dir_label(&query.dir);
    page.line(&format!("-*- mode: grep; default-directory: {dir} -*-"), [], None);
    page.line("", [], None);
    let kind = if query.literal { "string" } else { "regexp" };
    let is_sensitive = query.pattern().is_ok_and(|pattern| pattern.is_case_sensitive());
    let case = if is_sensitive { "case sensitive" } else { "ignoring case" };
    let files = if query.files.is_empty() { "*" } else { &query.files };
    let title = format!("grep \"{}\" ({files}, {kind}, {case})", query.pattern);
    page.line(&title, [(0..title.len(), Face::Heading)], None);
    let buffer = c.editor.show_listing(TITLE, LAYER, page);
    c.editor.features.results = Some(buffer);
    let request = c.editor.start(Task::Grep(query.clone()), Some(buffer), |e, answer, _| {
        let Some(buffer) = answer.owner else { return };
        match answer.reply {
            Reply::Matches(files) => {
                let (page, found) = matches(files);
                e.extend_listing(buffer, page);
                let search = e.features.grep.0.as_mut().filter(|s| s.request == answer.request);
                if let Some(search) = search {
                    search.found.extend(found);
                }
            }
            Reply::Searched(summary) => {
                let end = ending(&summary);
                let mut page = Page::default();
                page.line("", [], None);
                page.line(&format!("{end}{}", details(&summary)), [], None);
                e.extend_listing(buffer, page);
                e.echo(end);
            }
            _ => {}
        }
    });
    c.editor.features.grep = Grep(Some(Search { request, query, list: buffer, found: Vec::new() }));
    c.echo("Searching…");
}

fn other_file(c: &mut Context<'_>, direction: i64) -> CommandResult {
    step_to_item(c, direction, |from, to| match (from, to) {
        (Target::File { path: a, .. }, Target::File { path: b, .. }) => a != b,
        _ => false,
    })
}

/// 一覧の行と、置き換えるために覚えておくもの。
fn matches(files: Vec<FileMatches>) -> (Page, Vec<Found>) {
    let mut page = Page::default();
    let mut all = Vec::new();
    for file in files {
        let encoding = match file.encoding.as_str() {
            UTF8 => String::new(),
            other => format!(" [{other}]"),
        };
        let mut lines = Vec::new();
        for line in file.lines {
            let number = (line.line + 1).to_string();
            let head = format!("{}{encoding}:{number}:", file.name);
            let shown = line.found.iter().filter(|m| line.text.get(m.start..m.end).is_some());
            let mut spans = vec![(0..file.name.len(), Face::Function)];
            spans.push((head.len() - 1 - number.len()..head.len() - 1, Face::Number));
            spans.extend(shown.map(|m| (head.len() + m.start..head.len() + m.end, Face::Match)));
            let columns = line.found.first().cloned();
            let MatchedLine { line, text, is_cut, .. } = line;
            let found = Rc::new(FoundLine { line, text, is_cut });
            let spot = columns.map(|columns| Spot::Found(found.clone(), columns));
            let rest = if is_cut { "…" } else { "" };
            let target = Target::File { path: file.path.clone(), spot };
            page.line(&format!("{head}{}{rest}", found.text), spans, Some(target));
            lines.push(found);
        }
        all.push(Found { path: file.path, name: file.name, lines });
    }
    (page, all)
}

fn ending(summary: &SearchSummary) -> String {
    let matches = counted(summary.matches, "match");
    match &summary.end {
        SearchEnd::Failed(reason) => format!("Grep exited abnormally: {reason}"),
        SearchEnd::Killed => "Grep killed".into(),
        SearchEnd::Limit => format!("Grep stopped at the limit with {matches}"),
        SearchEnd::Finished if summary.matches == 0 => "Grep finished with no matches found".into(),
        SearchEnd::Finished => format!("Grep finished with {matches} found"),
    }
}

fn details(summary: &SearchSummary) -> String {
    let things = |n: usize, what: &str, end: &str| (n > 0).then(|| counted(n, what) + end);
    let states = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}"));
    let parts = [
        things(summary.files, "file", ""),
        things(summary.binary, "binary file", " skipped"),
        states(summary.too_large, "too large"),
        things(summary.links, "link", " not followed"),
        states(summary.unreadable, "unreadable"),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    if parts.is_empty() { String::new() } else { format!(" ({})", parts.join(", ")) }
}
