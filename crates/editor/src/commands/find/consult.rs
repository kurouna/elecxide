//! 語を打って行へ飛ぶ (consult-line)。

use std::ops::Range;

use constants::listing::{CONSULT_MAX_LINES, LINE_BYTES};
use text::{Pattern, Text, is_case_sensitive};

use crate::command::{Accepts, ArgSpec, Ask, Candidate, CommandSpec, Picker, Source};
use crate::commands::find::jump;
use crate::commands::{INTERNAL, TEXT};
use crate::editor::Editor;

const NAME: &str = "consult-line";

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(NAME, "Go to a line by typing some words in it", TEXT, |c| {
        let at = locate(c.editor.buffer().text(), c.arg(0)).ok_or("No such line")?;
        let mut doc = c.doc();
        doc.leave_mark();
        doc.set_cursor(at.start);
        Ok(())
    })
    .requires(|e| {
        let text = e.buffer().text();
        let has_lines = text.chunks(0..text.len()).any(|chunk| !chunk.trim().is_empty());
        if has_lines { Ok(()) } else { Err("No lines to select".into()) }
    })
    .args(&[ArgSpec::new(Source::Pick(&LINES), |_| "Go to line: ".into()).preview(show)]),
    CommandSpec::new("consult-line-avy", "Label the first word on the screen", INTERNAL, |c| {
        let asking = c.editor.mode.prompt().filter(|p| p.command.name == NAME);
        let typed = asking.ok_or("Not available here")?.input();
        c.editor.close_minibuffer();
        jump::start(c, typed.split_whitespace().next().unwrap_or_default())
    }),
];

const LINES: Picker = Picker {
    history: "",
    candidates: lines,
    accepts: Accepts::Selected,
    select: |ask, typed, all| {
        if !typed.trim().is_empty() {
            return Some(0);
        }
        // 今の行。空の行にいるなら近い方
        let e = ask.editor;
        let here = e.buffer().text().line_of(e.view().cursor) + 1;
        let line = |c: &Candidate| parse(&c.value).map_or(0, |(line, _)| line);
        (0..all.len()).min_by_key(|i| line(&all[*i]).abs_diff(here))
    },
};

/// 値は `行:始め-終わり`。桁は行の中のバイトで、最初に合った語の範囲。
fn candidate(text: &Text, line: usize, found: Range<usize>) -> Option<Candidate> {
    let range = text.line_range(line);
    let shown = text.slice(range.start..text.floor(range.end.min(range.start + LINE_BYTES)));
    (!shown.trim().is_empty()).then(|| {
        let n = line + 1;
        Candidate::labelled(format!("{n}:{}-{}", found.start, found.end), format!("{n}: {shown}"))
    })
}

fn parse(value: &str) -> Option<(usize, Range<usize>)> {
    let (line, columns) = value.split_once(':').unwrap_or((value, "0-0"));
    let (start, end) = columns.split_once('-')?;
    Some((line.trim().parse().ok()?, start.parse().ok()?..end.parse().ok()?))
}

fn locate(text: &Text, value: &str) -> Option<Range<usize>> {
    let (line, columns) = parse(value)?;
    let range = text.line_range(line.checked_sub(1).filter(|l| *l < text.line_count())?);
    let at = |column: usize| text.floor((range.start + column).min(range.end));
    Some(at(columns.start)..at(columns.end))
}

/// 打つ前は今の行のまわり、打てばすべての語を含む行を上から。
fn lines(ask: &Ask<'_>, typed: &str) -> Vec<Candidate> {
    let text = ask.editor.buffer().text();
    let is_sensitive = is_case_sensitive(typed, ask.editor.settings().case_sensitive_search);
    let words: Vec<_> = typed.split_whitespace().map(|w| Pattern::literal(w, is_sensitive)).collect();
    let Some(first) = words.first() else {
        let here = text.line_of(ask.editor.view().cursor);
        let blank = |line: &usize| candidate(text, *line, 0..0);
        let mut above: Vec<_> =
            (0..here).rev().filter_map(|l| blank(&l)).take(CONSULT_MAX_LINES / 2).collect();
        above.reverse();
        let rest = CONSULT_MAX_LINES - above.len();
        above.extend((here..text.line_count()).filter_map(|l| blank(&l)).take(rest));
        return above;
    };
    let mut found = Vec::new();
    let mut from = 0;
    while found.len() < CONSULT_MAX_LINES
        && let Some(at) = first.find_forward(text, from)
    {
        let line = text.line_of(at.start);
        let range = text.line_range(line);
        let content = text.slice(range.clone());
        let places: Option<Vec<_>> = words.iter().map(|w| w.matches_in(&content).next()).collect();
        let leftmost = places.and_then(|p| p.into_iter().min_by_key(|m| m.start));
        found.extend(leftmost.and_then(|m| candidate(text, line, m)));
        from = range.end + 1;
        if from > text.len() {
            break;
        }
    }
    found
}

/// 選んでいる行を、確定する前に見せる。
fn show(editor: &mut Editor, value: &str) {
    let Some(at) = locate(editor.buffer().text(), value) else { return };
    let id = editor.view().buffer;
    let mut doc = editor.pane();
    doc.set_cursor(at.start);
    let locus = doc.buffer.span(at);
    editor.display.locus = Some((id, locus));
}
