//! grep の結果を、ファイルを順に開きながら置き換える。保存はしない。
//!
//! 並べた行を今の本文と突き合わせ、同じ行だけを相手にする。ファイルを開く間に打ったキーは、ほかの開くときと同じに待たされる。

use std::collections::VecDeque;
use std::ops::Range;
use std::path::{Path, PathBuf};

use constants::search::NEARBY;
use text::{Pattern, Text, normalize_newlines};

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source, counted};
use crate::commands::find::grep::running;
use crate::commands::{INTERNAL, TEXT};
use crate::editor::Editor;
use crate::event::{FileMatches, LoadedFile, OpenError};
use crate::input::keys::keymap::Layer;
use crate::input::mode::Mode;
use crate::model::buffer::{BufferId, BufferKind};
use crate::model::doc::Point;
use crate::model::marks::Span;
use crate::model::undo::EditKind;
use crate::outside::files::{OpenPlan, OpenUse};
use crate::search::replace::{Asked, QueryReplace, Template, matches_in_line};

pub(crate) const LAYER: Layer = Layer("grep-query-replace");

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(
        "grep-query-replace",
        "Replace the matches of the last grep in every file, asking each time",
        TEXT,
        start,
    )
    .requires(|e| match (running(e), e.features.grep.found()) {
        (Some(_), _) => Err("Wait for the search to finish (or stop it with kill-grep)".into()),
        (_, []) => Err("No grep results to replace".into()),
        _ => Ok(()),
    })
    .args(&[ArgSpec::new(Source::Text("replace"), |ask| {
        let pattern = ask.editor.features.grep.query().map(|q| q.pattern.as_str()).unwrap_or_default();
        format!("Replace {pattern} in the results with: ")
    })
    .check(|ask, typed| plan(ask, &typed).map(|_| typed))]),
    CommandSpec::new(
        "query-replace-all-files",
        "Replace all remaining matches in every file",
        INTERNAL,
        |c| rest(c, true),
    ),
    CommandSpec::new("query-replace-skip-file", "Skip the remaining matches of this file", INTERNAL, |c| {
        let Some(session) = c.editor.mode.take_replace() else { return Ok(()) };
        if let Some(mut sweep) = session.sweep {
            sweep.hits.clear();
            c.editor.sweep_on(sweep);
        }
        Ok(())
    }),
];

/// 一致のあったファイル。
#[derive(Clone, Debug)]
pub(crate) struct Found {
    path: PathBuf,
    /// 探したフォルダからのパス。
    name: String,
    lines: Vec<FoundLine>,
}

#[derive(Clone, Debug)]
struct FoundLine {
    line: usize,
    text: String,
    /// `text` は行の頭だけ。
    is_cut: bool,
}

impl From<FileMatches> for Found {
    fn from(file: FileMatches) -> Self {
        let line = |l: crate::event::MatchedLine| FoundLine { line: l.line, text: l.text, is_cut: l.is_cut };
        Self { path: file.path, name: file.name, lines: file.lines.into_iter().map(line).collect() }
    }
}

/// 置き換えの途中。
#[derive(Debug)]
pub(crate) struct Sweep {
    pattern: Pattern,
    template: Template,
    /// まだ見ていないファイル。
    files: VecDeque<Found>,
    /// 今のファイルと、その残りの一致。
    file: Option<(BufferId, String)>,
    hits: VecDeque<(Span, Asked)>,
    /// 今のファイルを、もう画面に出した。
    is_shown: bool,
    /// 残りのファイルも尋ねない。
    is_all: bool,
    replaced: usize,
    touched: Vec<BufferId>,
    changed: usize,
    read_only: usize,
    missing: usize,
    unreadable: usize,
}

fn plan(ask: &Ask<'_>, to: &str) -> Result<(Pattern, Template), String> {
    let query = ask.editor.features.grep.query().ok_or("No grep results to replace")?;
    parts(query, to)
}

fn parts(query: &crate::event::GrepQuery, to: &str) -> Result<(Pattern, Template), String> {
    let to = normalize_newlines(to.to_owned());
    let pattern = query.pattern()?;
    let template =
        if query.literal { Template::literal(&to) } else { Template::parse(&to, pattern.groups())? };
    Ok((pattern, template))
}

fn start(c: &mut Context<'_>) -> CommandResult {
    let grep = &c.editor.features.grep;
    let (pattern, template) = parts(grep.query().ok_or("No grep results to replace")?, c.arg(0))?;
    let files = grep.found().iter().cloned().collect();
    c.editor.sweep_on(Box::new(Sweep {
        pattern,
        template,
        files,
        file: None,
        hits: VecDeque::new(),
        is_shown: false,
        is_all: false,
        replaced: 0,
        touched: Vec::new(),
        changed: 0,
        read_only: 0,
        missing: 0,
        unreadable: 0,
    }));
    Ok(())
}

fn rest(c: &mut Context<'_>, is_all: bool) -> CommandResult {
    if let Some(session) = c.editor.mode.take_replace() {
        c.editor.sweep_rest(session, is_all);
    }
    Ok(())
}

impl Editor {
    /// 次の一致を尋ねる。今のファイルに無ければ、次のファイルへ進む。
    pub(super) fn sweep_on(&mut self, mut sweep: Box<Sweep>) {
        loop {
            if let Some(id) = sweep.file.as_ref().map(|(id, _)| *id)
                && let Some((at, asked)) = sweep.hits.pop_front()
            {
                match self.buffers.get(id).and_then(|b| asked.at(&at, b.text())) {
                    Some(found) => return self.sweep_ask(sweep, id, found, (at, asked)),
                    None => sweep.changed += 1,
                }
                continue;
            }
            let Some(next) = sweep.files.front() else { return self.finish_sweep(&sweep) };
            let Some(id) = self.buffer_visiting(&next.path).filter(|id| !self.buffers[*id].is_unread) else {
                let path = next.path.clone();
                self.features.sweep = Some(sweep);
                return self.start_opening(OpenPlan { path, usage: OpenUse::Sweep });
            };
            self.sweep_file(&mut sweep, id, false);
        }
    }

    /// 頼んだファイルを読み終えた。
    pub(crate) fn sweep_opened(&mut self, path: &Path, loaded: Result<LoadedFile, OpenError>) {
        let Some(mut sweep) = self.features.sweep.take() else { return };
        match loaded {
            Ok(loaded) => {
                let is_new = self.buffer_visiting(path).is_none();
                let id = self.add_file(path, Some(loaded), false);
                self.notes.echo = None;
                self.sweep_file(&mut sweep, id, is_new);
            }
            Err(why) => {
                let is_gone = why == OpenError::NotFound;
                *(if is_gone { &mut sweep.missing } else { &mut sweep.unreadable }) += 1;
                sweep.files.pop_front();
            }
        }
        self.sweep_on(sweep);
    }

    /// 次のファイルに入る。`is_new` は、このために開いたもの。することが無ければ、開かなかったことにする。
    fn sweep_file(&mut self, sweep: &mut Sweep, id: BufferId, is_new: bool) {
        let Some(found) = sweep.files.pop_front() else { return };
        sweep.file = None;
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        if buffer.read_only {
            sweep.read_only += 1;
        } else {
            let (lines, lost) = locate(buffer.text(), &found.lines);
            sweep.changed += lost;
            let hits = lines
                .into_iter()
                .flat_map(|line| matches_in_line(buffer.text(), line, &sweep.pattern, &sweep.template));
            let hits: Vec<_> = hits.collect();
            sweep.hits = hits.into_iter().map(|(at, asked)| (buffer.span(at), asked)).collect();
        }
        if sweep.hits.is_empty() {
            if is_new {
                self.remove_buffer(id);
            }
            return;
        }
        (sweep.file, sweep.is_shown) = (Some((id, found.name)), false);
        if sweep.is_all {
            self.sweep_file_rest(sweep);
        }
    }

    fn sweep_ask(&mut self, mut sweep: Box<Sweep>, id: BufferId, found: Range<usize>, hit: (Span, Asked)) {
        if !sweep.is_shown {
            let before = self.windows.configuration();
            self.windows.focus_target();
            if self.buffer().kind == BufferKind::Listing {
                self.select_window_for(id);
            }
            if self.view().buffer != id {
                self.show_buffer(id);
            }
            self.windows.record(before);
            // 元の位置には `C-u C-SPC` で戻れる
            let mut doc = self.doc();
            doc.push_mark();
            doc.clear_mark();
            sweep.is_shown = true;
        }
        self.doc().set_cursor(found.end);
        self.display.reveal = true;
        let (at, asked) = hit;
        let name = sweep.file.as_ref().map(|(_, name)| name.as_str()).unwrap_or_default();
        let shown = |s: &str| if s.is_empty() { "(nothing)".into() } else { s.replace('\n', "\\n") };
        let (was, with) = (shown(&asked.was), shown(&asked.with));
        let label = format!("Query replacing {was} with {with} in {name}: (y, n, !, Y, N, ., q) ");
        let (pattern, template) = (sweep.pattern.clone(), sweep.template.clone());
        let session = QueryReplace { pattern, template, label, at, asked, done: 0, sweep: Some(sweep) };
        self.mode = Mode::Replace(Box::new(session));
    }

    pub(super) fn sweep_answer(&mut self, session: QueryReplace, yes: bool, go_on: bool) {
        let QueryReplace { at, asked, sweep: Some(mut sweep), .. } = session else { return };
        if yes {
            self.sweep_replace(&mut sweep, vec![(at, asked)]);
        }
        if go_on { self.sweep_on(sweep) } else { self.finish_sweep(&sweep) }
    }

    /// 尋ねている一致から後を、まとめて置き換える。`is_all` なら、残りのファイルも。
    pub(super) fn sweep_rest(&mut self, session: QueryReplace, is_all: bool) {
        let QueryReplace { at, asked, sweep: Some(mut sweep), .. } = session else { return };
        sweep.hits.push_front((at, asked));
        sweep.is_all = is_all;
        self.sweep_file_rest(&mut sweep);
        self.sweep_on(sweep);
    }

    fn sweep_file_rest(&mut self, sweep: &mut Sweep) {
        let hits = std::mem::take(&mut sweep.hits).into();
        self.sweep_replace(sweep, hits);
    }

    /// 今のファイルで置き換える。undo は 1 回で戻る。尋ねた後に変わっていた所は、触らない。
    fn sweep_replace(&mut self, sweep: &mut Sweep, hits: Vec<(Span, Asked)>) {
        let Some(id) = sweep.file.as_ref().map(|(id, _)| *id) else { return };
        let all = hits.len();
        let is_shown = sweep.is_shown;
        let done = self.with_doc(id, |doc| {
            if doc.buffer.read_only {
                return 0;
            }
            let now = |(at, asked): (Span, Asked)| Some((asked.at(&at, doc.text())?, asked.with));
            let edits: Vec<_> = hits.into_iter().filter_map(now).collect();
            let cursor = doc.cursor();
            let at = match edits.last() {
                Some((last, _)) if is_shown => last.end,
                _ => cursor,
            };
            let before = edits.iter().filter(|(range, _)| range.end <= at);
            let moved = before.fold(at as isize, |at, (r, with)| at + with.len() as isize - r.len() as isize);
            doc.break_undo();
            doc.edit(&edits, EditKind::Paste, Point::At(moved.max(0) as usize));
            doc.break_undo();
            edits.len()
        });
        let done = done.unwrap_or(0);
        sweep.changed += all - done;
        sweep.replaced += done;
        if done > 0 && !sweep.touched.contains(&id) {
            sweep.touched.push(id);
        }
    }

    /// 終えて、したことを知らせる。
    pub(crate) fn finish_sweep(&mut self, sweep: &Sweep) {
        let skipped = [
            (sweep.changed, "changed"),
            (sweep.read_only, "read-only"),
            (sweep.unreadable, "unreadable"),
            (sweep.missing, "missing"),
        ];
        let skipped = skipped.into_iter().filter(|(n, _)| *n > 0);
        let skipped: Vec<_> = skipped.map(|(n, why)| format!("{n} {why}")).collect();
        let skipped =
            if skipped.is_empty() { String::new() } else { format!(" (skipped {})", skipped.join(", ")) };
        let is_modified = |id: &&BufferId| self.buffers.get(**id).is_some_and(|b| b.is_modified());
        let unsaved = match sweep.touched.iter().filter(is_modified).count() {
            0 => String::new(),
            n => format!("; {} not saved yet", counted(n, "file")),
        };
        let (replaced, files) = (counted(sweep.replaced, "occurrence"), counted(sweep.touched.len(), "file"));
        self.echo(format!("Replaced {replaced} in {files}{skipped}{unsaved}"));
    }
}

/// 並べた行の、今の場所。上に行が増えたり減ったりしていても、順を保って近くを探す。見つからない行の数も返す。
fn locate(text: &Text, lines: &[FoundLine]) -> (Vec<Range<usize>>, usize) {
    let mut places = Vec::new();
    // 次に探し始める行と、ここまでのずれ
    let (mut next, mut shift, mut lost) = (0, 0, 0);
    for found in lines {
        let is_same = |line: &usize| {
            let at = text.line_range(*line);
            let has_length =
                if found.is_cut { at.len() > found.text.len() } else { at.len() == found.text.len() };
            has_length && text.slice(at.start..text.floor(at.start + found.text.len())) == found.text
        };
        let expected = found.line.saturating_add_signed(shift);
        let near = (0..=NEARBY).flat_map(|d| [expected.checked_sub(d), expected.checked_add(d)]).flatten();
        let mut near = near.filter(|line| (next..text.line_count()).contains(line));
        match near.find(is_same) {
            Some(line) => {
                places.push(text.line_range(line));
                (next, shift) = (line + 1, line as isize - found.line as isize);
            }
            None => lost += 1,
        }
    }
    (places, lost)
}
