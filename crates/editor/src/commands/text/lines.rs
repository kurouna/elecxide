//! 行を単位にする編集。

use std::ops::Range;

use text::{Pattern, joins_without_space};
use transform::{
    Duplicates, Filter, LastNewline, align, duplicate_lines, filter_lines, is_blank_line, remove_lines,
    sort_lines, trailing_whitespace,
};

use crate::command::{CommandResult, CommandSpec, Context, Prefix, counted, repeated};
use crate::commands::prompt;
use crate::commands::text::motion::indentation_end;
use crate::commands::text::rectangle;
use crate::commands::{EDITS, EDITS_REGION, NO_REGION};
use crate::model::doc::{Doc, Point};
use crate::model::undo::EditKind;

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(
        "delete-blank-lines",
        "Leave just one blank line around point",
        EDITS,
        delete_blank_lines,
    ),
    CommandSpec::new("delete-trailing-whitespace", "Delete trailing whitespace in the buffer", EDITS, |c| {
        trailing(c, false)
    }),
    CommandSpec::new(
        "delete-trailing-whitespace-region",
        "Delete trailing whitespace in the region",
        EDITS_REGION,
        |c| trailing(c, true),
    ),
    CommandSpec::new("join-line", "Join the current line with the next one", EDITS, join_line),
    CommandSpec::new("duplicate-line", "Duplicate the current line below", EDITS, |c| duplicate(c, false)),
    CommandSpec::new("duplicate-dwim", "Duplicate the region, or the current line", EDITS, |c| {
        duplicate(c, true)
    }),
    CommandSpec::new("comment-dwim", "Comment or uncomment the region", EDITS, |c| comment(c, Comment::Dwim)),
    CommandSpec::new("comment-region", "Comment out every line in the region", EDITS, |c| {
        comment(c, Comment::Add)
    }),
    CommandSpec::new("uncomment-region", "Uncomment every line in the region", EDITS, |c| {
        comment(c, Comment::Remove)
    }),
    CommandSpec::new("comment-line", "Comment or uncomment lines and move on", EDITS, |c| {
        comment(c, Comment::Lines)
    }),
    CommandSpec::new("sort-lines", "Sort the lines in the region", EDITS_REGION, sort),
    CommandSpec::new(
        "delete-duplicate-lines",
        "Delete duplicate lines in the region, keeping the first of each",
        EDITS_REGION,
        delete_duplicates,
    ),
    CommandSpec::new("keep-lines", "Delete the lines that do not match a regexp", EDITS, |c| {
        filter(c, Filter::Keep)
    })
    .args(&[prompt::regexp(|_| "Keep lines matching regexp: ".into())]),
    CommandSpec::new("flush-lines", "Delete the lines that match a regexp", EDITS, |c| {
        filter(c, Filter::Flush)
    })
    .args(&[prompt::regexp(|_| "Flush lines matching regexp: ".into())]),
    CommandSpec::new("align-regexp", "Align the lines of the region on a regexp", EDITS_REGION, align_regexp)
        .args(&[prompt::regexp(|_| "Align regexp: ".into())]),
];

/// 選択範囲 (矩形でもよい) がかかっている行。最後の行の先頭で終わる選択は、その行を含めない。
pub(in crate::commands) fn selected_lines(doc: &Doc<'_>) -> Option<Range<usize>> {
    let range = doc.region().filter(|r| !r.is_empty())?;
    let text = doc.text();
    let first = text.line_of(range.start);
    let last = text.line_of(range.end);
    let last = if last > first && text.line_start(last) == range.end { last - 1 } else { last };
    Some(first..last + 1)
}

/// 選んだ所に掛かる行。終わりが行頭でも、その行を含める。
fn touched_lines(doc: &Doc<'_>) -> Option<Range<usize>> {
    let range = doc.region().filter(|r| !r.is_empty())?;
    Some(doc.text().line_of(range.start)..doc.text().line_of(range.end) + 1)
}

/// 空行の並びの上なら 1 つにする (1 つだけなら消す)。空行でなければ、すぐ下の空行を消す。
fn delete_blank_lines(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let text = doc.text();
    let last = text.line_count() - 1;
    let line = text.line_of(doc.cursor());
    let on_blank = is_blank_line(text, line);
    let mut first = if on_blank { line } else { line + 1 };
    while on_blank && first > 0 && is_blank_line(text, first - 1) {
        first -= 1;
    }
    let mut end = first;
    while end <= last && is_blank_line(text, end) {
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

/// 行末の空白を消す。`region` なら選択範囲だけで、無ければ断る。
fn trailing(c: &mut Context<'_>, region: bool) -> CommandResult {
    let mut doc = c.doc();
    let selected = doc.region().filter(|r| !r.is_empty());
    let edits = trailing_whitespace(doc.text(), selected.unwrap_or(0..doc.len()));
    doc.edit(&edits, EditKind::Paste, Point::Before);
    let place = if region { " in region" } else { "" };
    c.echo(if edits.is_empty() {
        format!("No trailing whitespace{}", if region { place } else { " to delete" })
    } else {
        format!("Deleted trailing whitespace on {}{place}", counted(edits.len(), "line"))
    });
    Ok(())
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
    if dwim && c.doc().view.is_rectangle() {
        return rectangle::duplicate(c);
    }
    let count = c.count();
    let mut doc = c.doc();
    if let Some(range) = doc.selection().filter(|_| dwim) {
        let copy = repeated(&doc.text().slice(range.clone()), count)?;
        let cursor = doc.cursor();
        doc.replace_to(range.end..range.end, &copy, EditKind::Paste, cursor);
        return Ok(());
    }
    let line = doc.cursor_line();
    let copy = repeated(&format!("\n{}", doc.text().slice(line.clone())), count)?;
    let cursor = doc.cursor();
    doc.replace_to(line.end..line.end, &copy, EditKind::Paste, cursor);
    Ok(())
}

fn sort(c: &mut Context<'_>) -> CommandResult {
    let reverse = c.prefix.is_some();
    let mut doc = c.doc();
    let lines = selected_lines(&doc).ok_or(NO_REGION)?;
    let edits = sort_lines(doc.text(), lines, reverse);
    doc.edit(&edits, EditKind::Paste, Point::After);
    Ok(())
}

/// `C-u` は最後の 1 つを残し、2 回は隣り合ったものだけを、3 回は空の行を残して消す。
fn delete_duplicates(c: &mut Context<'_>) -> CommandResult {
    let which = match c.prefix {
        Some(Prefix::Universal(4)) => Duplicates::KeepLast,
        Some(Prefix::Universal(16)) => Duplicates::Adjacent,
        Some(Prefix::Universal(64)) => Duplicates::KeepBlanks,
        _ => Duplicates::KeepFirst,
    };
    let mut doc = c.doc();
    let lines = selected_lines(&doc).ok_or(NO_REGION)?;
    let found = duplicate_lines(doc.text(), lines, which);
    let edits = remove_lines(doc.text(), &found, LastNewline::Remove);
    doc.edit(&edits, EditKind::Paste, Point::Before);
    c.echo(match found.len() {
        0 => "No duplicate lines found".into(),
        n => format!("Deleted {}", counted(n, "duplicate line")),
    });
    Ok(())
}

/// 選択範囲の中か、カーソルから末尾まで。
fn filter(c: &mut Context<'_>, filter: Filter) -> CommandResult {
    let pattern =
        Pattern::regexp(c.arg(0), c.editor.settings().case_sensitive_search).map_err(|e| e.to_string())?;
    let mut doc = c.doc();
    let selected = doc.region().filter(|r| !r.is_empty());
    let place = if selected.is_some() { "in the region" } else { "from the cursor to the end" };
    let range = selected.unwrap_or(doc.cursor()..doc.len());
    let found = filter_lines(doc.text(), range, &pattern, filter);
    let edits = remove_lines(doc.text(), &found, LastNewline::Keep);
    doc.edit(&edits, EditKind::Paste, Point::Before);
    let kind = if filter == Filter::Keep { "non-matching" } else { "matching" };
    c.echo(match found.len() {
        0 => format!("No {kind} lines {place}"),
        n => format!("Deleted {}", counted(n, &format!("{kind} line"))),
    });
    Ok(())
}

fn align_regexp(c: &mut Context<'_>) -> CommandResult {
    let pattern =
        Pattern::regexp(c.arg(0), c.editor.settings().case_sensitive_search).map_err(|e| e.to_string())?;
    let tab_width = c.editor.settings().tab_width;
    let mut doc = c.doc();
    let lines = selected_lines(&doc).ok_or(NO_REGION)?;
    let (edits, count) = align(doc.text(), lines, &pattern, tab_width);
    doc.edit(&edits, EditKind::Paste, Point::After);
    c.echo(if edits.is_empty() {
        format!("No alignment needed for: {}", c.arg(0))
    } else {
        format!("Aligned {}", counted(count, "line"))
    });
    Ok(())
}

// --- コメント ---

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comment {
    /// 付いていれば外し、でなければ付ける。
    Dwim,
    /// `Dwim` と同じで、数だけの行に働いて次の行へ進む。
    Lines,
    Add,
    Remove,
}

fn comment(c: &mut Context<'_>, how: Comment) -> CommandResult {
    let whole_lines = how == Comment::Lines;
    let count = c.count();
    if whole_lines && count == 0 {
        return Ok(());
    }
    let mut doc = c.doc();
    let language = doc.buffer.language;
    let marks = match (language.line_comment, language.block_comment) {
        (Some(line), _) => (line, None),
        (None, Some((open, close))) => (open, Some(close)),
        (None, None) => return Err(format!("No comment syntax is defined for {}", language.name)),
    };
    let last = doc.text().line_count();
    let here = doc.text().line_of(doc.cursor());
    let selected = if whole_lines { touched_lines(&doc) } else { selected_lines(&doc) };
    // 選んでいれば、その行だけに働いて動かない
    let advances = whole_lines && selected.is_none();
    let lines = selected.unwrap_or(if whole_lines && count < 0 {
        here.saturating_add_signed(count as isize + 1)..here + 1
    } else if whole_lines {
        here..(here + count as usize).min(last)
    } else {
        here..here + 1
    });
    let content = || lines.clone().map(|l| doc.text().line(l)).filter(|l| !l.trim().is_empty());
    let uncomment = match how {
        Comment::Add => false,
        Comment::Remove => true,
        _ => content().next().is_some() && content().all(|l| is_commented(&l, marks)),
    };
    let edits: Vec<_> = lines
        .clone()
        .filter(|l| (lines.len() == 1 && !whole_lines) || !is_blank_line(doc.text(), *l))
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
        if advances {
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

/// 初めの印の後。`REM` のような語の印は、`REMOTE` のような名前の初めとは別のもの。
fn after_mark<'a>(body: &'a str, mark: &str) -> Option<&'a str> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let rest = body.strip_prefix(mark)?;
    (!mark.ends_with(is_word) || !rest.starts_with(is_word)).then_some(rest)
}

fn is_commented(line: &str, (open, close): Marks<'_>) -> bool {
    let body = line.trim();
    after_mark(body, open).is_some() && close.is_none_or(|c| body.ends_with(c))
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
    let Some(body) = after_mark(&line[at..], open) else { return Vec::new() };
    let body = body.strip_prefix(' ').unwrap_or(body);
    let start = line.len() - body.len();
    let mut edits = vec![(at..start, String::new())];
    if let Some(inner) = close.and_then(|c| body.trim_end().strip_suffix(c)) {
        let inner = inner.strip_suffix(' ').unwrap_or(inner);
        edits.push((start + inner.len()..line.len(), String::new()));
    }
    edits
}
