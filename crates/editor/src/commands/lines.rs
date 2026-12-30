//! 行を単位にする編集。

use std::ops::Range;

use text::Text;

use super::{EDITS, NO_REGION, motion::indentation_end};
use crate::command::{CommandResult, CommandSpec, Context, Prefix, repeated};
use crate::model::doc::{Doc, Point};
use crate::model::undo::EditKind;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(
        "delete-blank-lines",
        "Leave just one blank line around point",
        EDITS,
        delete_blank_lines,
    ),
    CommandSpec::new(
        "delete-trailing-whitespace",
        "Delete trailing whitespace in the buffer",
        EDITS,
        trailing,
    ),
    CommandSpec::new("join-line", "Join the current line with the next one", EDITS, join_line),
    CommandSpec::new("duplicate-line", "Duplicate the current line below", EDITS, |c| duplicate(c, false)),
    CommandSpec::new("duplicate-dwim", "Duplicate the region, or the current line", EDITS, |c| {
        duplicate(c, true)
    }),
    CommandSpec::new("comment-dwim", "Comment or uncomment the region", EDITS, |c| comment(c, false)),
    CommandSpec::new("comment-line", "Comment or uncomment lines and move on", EDITS, |c| comment(c, true)),
    CommandSpec::new("sort-lines", "Sort the lines in the region", EDITS, sort_lines),
];

/// 選択範囲がかかっている行。最後の行の先頭で終わる選択は、その行を含めない。
pub(super) fn selected_lines(doc: &Doc<'_>) -> Option<Range<usize>> {
    let range = doc.selection()?;
    let text = doc.text();
    let first = text.line_of(range.start);
    let last = text.line_of(range.end);
    let last = if last > first && text.line_start(last) == range.end { last - 1 } else { last };
    Some(first..last + 1)
}

fn is_blank(text: &Text, line: usize) -> bool {
    text.line(line).trim().is_empty()
}

/// 空行の並びの上なら 1 つにする (1 つだけなら消す)。空行でなければ、すぐ下の空行を消す。
fn delete_blank_lines(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let text = doc.text();
    let last = text.line_count() - 1;
    let line = text.line_of(doc.cursor());
    let on_blank = is_blank(text, line);
    let mut first = if on_blank { line } else { line + 1 };
    while on_blank && first > 0 && is_blank(text, first - 1) {
        first -= 1;
    }
    let mut end = first;
    while end <= last && is_blank(text, end) {
        end += 1;
    }
    if first >= end {
        return Ok(());
    }
    let keep = if on_blank && end - first > 1 { "\n" } else { "" };
    let range = if end <= last {
        text.line_start(first)..text.line_start(end)
    } else if first == 0 {
        0..text.len()
    } else {
        // 末尾の空行は、前の行の改行を 1 つ残して消す
        text.line_start(first)..text.len()
    };
    let cursor = if on_blank { range.start } else { doc.cursor() };
    doc.replace_to(range, keep, EditKind::Paste, cursor);
    Ok(())
}

fn trailing(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let range = doc.selection().unwrap_or(0..doc.len());
    let source = doc.text().slice(range.clone()).into_owned();
    let mut end = range.start;
    let mut edits = Vec::new();
    for line in source.split('\n') {
        let kept = line.trim_end_matches([' ', '\t', '\u{3000}']).len();
        if kept < line.len() {
            edits.push((end + kept..end + line.len(), ""));
        }
        end += line.len() + 1;
    }
    doc.edit(&edits, EditKind::Paste, Point::Before);
    Ok(())
}

/// 日本語のように、行をつなぐときに空白を入れない文字。
fn joins_without_space(c: char) -> bool {
    matches!(c as u32, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x3ffff)
}

fn join_line(c: &mut Context<'_>) -> CommandResult {
    let n = c.count();
    c.repeat(n, |doc| {
        let text = doc.text();
        let line = text.line_of(doc.cursor());
        if line + 1 >= text.line_count() {
            return;
        }
        let range = text.line_range(line);
        let head = range.start + text.slice(range).trim_end_matches([' ', '\t']).len();
        let tail = indentation_end(text, line + 1);
        let (before, after) = (text.char_before(head), text.char_at(tail));
        let no_space = head == text.line_start(line)
            || after.is_none_or(|a| a == '\n')
            || before.is_some_and(joins_without_space) && after.is_some_and(joins_without_space);
        let space = if no_space { "" } else { " " };
        doc.replace_to(head..tail, space, EditKind::Paste, head);
    });
    Ok(())
}

fn duplicate(c: &mut Context<'_>, dwim: bool) -> CommandResult {
    let count = c.count();
    let mut doc = c.doc();
    if let Some(range) = doc.selection().filter(|_| dwim) {
        let copy = repeated(&doc.text().slice(range.clone()), count)?;
        doc.replace_to(range.end..range.end, &copy, EditKind::Paste, range.end + copy.len());
        return Ok(());
    }
    let line = doc.cursor_line();
    let copy = repeated(&format!("\n{}", doc.text().slice(line.clone())), count)?;
    let cursor = doc.cursor();
    doc.replace_to(line.end..line.end, &copy, EditKind::Paste, cursor + copy.len());
    Ok(())
}

fn sort_lines(c: &mut Context<'_>) -> CommandResult {
    let reverse = matches!(c.prefix, Some(Prefix::Universal(_)));
    let mut doc = c.doc();
    let lines = selected_lines(&doc).ok_or(NO_REGION)?;
    let ranges: Vec<_> = lines.map(|l| doc.text().line_range(l)).collect();
    let before: Vec<_> = ranges.iter().map(|r| doc.text().slice(r.clone()).into_owned()).collect();
    let mut sorted = before.clone();
    sorted.sort_unstable();
    if reverse {
        sorted.reverse();
    }
    // 行の数は変わらないので、中身の変わる行だけを入れ替える
    let moved = ranges.into_iter().zip(sorted).zip(before);
    let edits: Vec<_> = moved.filter(|((_, new), old)| new != old).map(|(edit, _)| edit).collect();
    doc.edit(&edits, EditKind::Paste, Point::After);
    Ok(())
}

// --- コメント ---

fn comment(c: &mut Context<'_>, whole_lines: bool) -> CommandResult {
    let count = c.count();
    let mut doc = c.doc();
    let language = doc.buffer.language;
    let marks = match (language.line_comment, language.block_comment) {
        (Some(line), _) => (line, None),
        (None, Some((open, close))) => (open, Some(close)),
        (None, None) => return Err(format!("No comment syntax is defined for {}", language.name)),
    };
    let last = doc.text().line_count();
    let here = doc.text().line_of(doc.cursor());
    let lines = selected_lines(&doc).unwrap_or(if whole_lines && count < 0 {
        here.saturating_add_signed(count as isize + 1)..here + 1
    } else if whole_lines {
        here..(here + count.max(1) as usize).min(last)
    } else {
        here..here + 1
    });
    let content = || lines.clone().map(|l| doc.text().line(l)).filter(|l| !l.trim().is_empty());
    let uncomment = content().next().is_some() && content().all(|l| is_commented(&l, marks));
    let edits: Vec<_> = lines
        .clone()
        .filter(|l| lines.len() == 1 || !is_blank(doc.text(), *l))
        .flat_map(|l| {
            let start = doc.text().line_start(l);
            let line = doc.text().line(l);
            let edits = if uncomment { strip_comment(&line, marks) } else { add_comment(&line, marks) };
            edits.into_iter().map(move |(r, with)| (start + r.start..start + r.end, with))
        })
        .collect();
    doc.transaction(|doc| {
        // 印の前なら動かず、後ろなら文字に付いて動く
        doc.edit(&edits, EditKind::Comment, Point::Before);
        if whole_lines {
            // 続けて押すとブロックを進めるよう、次の行へ移る
            let target = if count < 0 { lines.start.saturating_sub(1) } else { lines.end.min(last - 1) };
            let at = doc.text().line_start(target);
            doc.set_cursor(at);
        }
    });
    Ok(())
}

type Marks<'a> = (&'a str, Option<&'a str>);

fn indent_len(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_commented(line: &str, (open, close): Marks<'_>) -> bool {
    let body = line.trim();
    body.starts_with(open) && close.is_none_or(|c| body.ends_with(c))
}

fn add_comment(line: &str, (open, close): Marks<'_>) -> Vec<(Range<usize>, String)> {
    let at = indent_len(line);
    let mut edits = vec![(at..at, format!("{open} "))];
    edits.extend(close.map(|c| (line.len()..line.len(), format!(" {c}"))));
    edits
}

/// 印と、その内側の空白 1 つを消す。
fn strip_comment(line: &str, (open, close): Marks<'_>) -> Vec<(Range<usize>, String)> {
    let at = indent_len(line);
    let Some(body) = line[at..].strip_prefix(open) else { return Vec::new() };
    let body = body.strip_prefix(' ').unwrap_or(body);
    let start = line.len() - body.len();
    let mut edits = vec![(at..start, String::new())];
    if let Some(inner) = close.and_then(|c| body.trim_end().strip_suffix(c)) {
        let inner = inner.strip_suffix(' ').unwrap_or(inner);
        edits.push((start + inner.len()..line.len(), String::new()));
    }
    edits
}
