use std::ops::Range;

use constants::editing::DABBREV_SCAN_BYTES;
use text::Text;

use super::{EDITS, EDITS_FIELD, FIELD, NONE, motion::indentation_end, typing};
use crate::buffer::BufferId;
use crate::command::{CommandResult, CommandSpec, Context, Prefix};
use crate::doc::Doc;
use crate::undo::EditKind;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("newline", "Insert a newline", EDITS, |c| typing::newline(c, false)),
    CommandSpec::new("newline-and-indent", "Insert a newline and indent", EDITS, |c| {
        typing::newline(c, true)
    }),
    CommandSpec::new("open-line", "Insert a newline after point", EDITS, open_line),
    CommandSpec::new("insert-tab-spaces", "Insert spaces for one tab stop", EDITS, tab),
    CommandSpec::new("delete-char", "Delete the character after point", EDITS_FIELD, |c| delete(c, 1)),
    CommandSpec::new("backward-delete-char", "Delete the character before point", EDITS_FIELD, |c| {
        delete(c, -1)
    }),
    CommandSpec::new(
        "delete-blank-lines",
        "Leave just one blank line around point",
        EDITS,
        delete_blank_lines,
    ),
    CommandSpec::new(
        "delete-horizontal-space",
        "Delete all spaces and tabs around point",
        EDITS_FIELD,
        |c| {
            let before_only = c.prefix.is_some();
            spaces(c, 0, before_only, false)
        },
    ),
    CommandSpec::new("just-one-space", "Delete all but one space around point", EDITS_FIELD, |c| {
        let keep = c.count().max(0) as usize;
        spaces(c, keep, false, false)
    }),
    CommandSpec::new(
        "just-one-space-extended",
        "Same as just-one-space, including full-width",
        EDITS_FIELD,
        |c| {
            let keep = c.count().max(0) as usize;
            spaces(c, keep, false, true)
        },
    ),
    CommandSpec::new(
        "delete-trailing-whitespace",
        "Delete trailing whitespace in the buffer",
        EDITS,
        trailing,
    ),
    CommandSpec::new("transpose-chars", "Swap the two characters around point", EDITS_FIELD, |c| {
        swap(c, transpose_chars)
    }),
    CommandSpec::new("transpose-words", "Swap the two words around point", EDITS_FIELD, |c| {
        swap(c, transpose_words)
    }),
    CommandSpec::new("transpose-lines", "Swap the current line with the one above it", EDITS, |c| {
        swap(c, transpose_lines)
    }),
    CommandSpec::new("join-line", "Join the current line with the next one", EDITS, join_line),
    CommandSpec::new("duplicate-line", "Duplicate the current line below", EDITS, |c| duplicate(c, false)),
    CommandSpec::new("duplicate-dwim", "Duplicate the region, or the current line", EDITS, |c| {
        duplicate(c, true)
    }),
    CommandSpec::new("upcase-word", "Uppercase to the end of the word", EDITS_FIELD, |c| {
        change_case(c, |s| s.to_uppercase())
    }),
    CommandSpec::new("downcase-word", "Lowercase to the end of the word", EDITS_FIELD, |c| {
        change_case(c, |s| s.to_lowercase())
    }),
    CommandSpec::new("capitalize-word", "Capitalize the word", EDITS_FIELD, |c| change_case(c, capitalize)),
    CommandSpec::new("comment-dwim", "Comment or uncomment the region", EDITS, |c| comment(c, false)),
    CommandSpec::new("comment-line", "Comment or uncomment lines and move on", EDITS, |c| comment(c, true)),
    CommandSpec::new("sort-lines", "Sort the lines in the region", EDITS, sort_lines),
    CommandSpec::new("undo", "Undo the last change", FIELD, |c| history(c, false)),
    CommandSpec::new("redo", "Redo the last undone change", FIELD, |c| history(c, true)),
    CommandSpec::new("quoted-insert", "Insert the next key as it is", EDITS, |c| {
        c.editor.quoting = Some(c.count());
        c.echo("C-q-");
        Ok(())
    }),
    CommandSpec::new("toggle-overwrite-mode", "Toggle overwrite mode", NONE, |c| {
        c.editor.overwrite = !c.editor.overwrite;
        c.echo(if c.editor.overwrite { "Overwrite mode enabled" } else { "Overwrite mode disabled" });
        Ok(())
    }),
    CommandSpec::new("dabbrev-expand", "Complete the word from words nearby", EDITS, dabbrev),
];

fn history(c: &mut Context<'_>, redo: bool) -> CommandResult {
    let count = c.count().max(1);
    for done in 0..count {
        let mut doc = c.doc();
        if doc.buffer.read_only {
            return Err(super::READ_ONLY.into());
        }
        if !(if redo { doc.redo() } else { doc.undo() }) {
            if done == 0 {
                return Err(
                    if redo { "No further redo information" } else { "No further undo information" }.into()
                );
            }
            break;
        }
    }
    c.echo(if redo { "Redo!" } else { "Undo!" });
    Ok(())
}

fn tab(c: &mut Context<'_>) -> CommandResult {
    let spaces = " ".repeat(c.editor.options.tab_width * c.count().max(0) as usize);
    let mut doc = c.doc();
    let range = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
    let end = range.start + spaces.len();
    doc.replace_to(range, &spaces, EditKind::Paste, end);
    Ok(())
}

fn open_line(c: &mut Context<'_>) -> CommandResult {
    let newlines = "\n".repeat(c.count().max(0) as usize);
    let mut doc = c.doc();
    let at = doc.cursor();
    doc.replace_to(at..at, &newlines, EditKind::Paste, at);
    Ok(())
}

/// 選んでいれば選択範囲を、でなければ `n` 文字を消す。
fn delete(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let n = c.count() * direction;
    let mut doc = c.doc();
    if let Some(range) = doc.selection() {
        doc.replace(range, "", EditKind::Paste);
        return Ok(());
    }
    let from = doc.cursor();
    let mut to = from;
    for _ in 0..n.unsigned_abs() {
        let next = if n > 0 { doc.text().next_grapheme(to) } else { doc.text().prev_grapheme(to) };
        let Some(next) = next else { break };
        to = next;
    }
    if from == to {
        return Err(if n > 0 { "End of buffer" } else { "Beginning of buffer" }.into());
    }
    doc.delete(from.min(to)..from.max(to));
    Ok(())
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

fn spaces(c: &mut Context<'_>, keep: usize, before_only: bool, full_width: bool) -> CommandResult {
    let is_space = |ch: char| ch == ' ' || ch == '\t' || full_width && ch == '\u{3000}';
    let mut doc = c.doc();
    let line = doc.cursor_line();
    let at = doc.cursor();
    let before = doc.text().slice(line.start..at).into_owned();
    let after = doc.text().slice(at..line.end).into_owned();
    let start = line.start + before.trim_end_matches(is_space).len();
    let end = if before_only { at } else { at + (after.len() - after.trim_start_matches(is_space).len()) };
    let kept = " ".repeat(keep);
    doc.replace_to(start..end, &kept, EditKind::Paste, start + keep);
    Ok(())
}

fn trailing(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let range = doc.selection().unwrap_or(0..doc.len());
    let source = doc.text().slice(range.clone()).into_owned();
    let trimmed: Vec<_> = source.split('\n').map(|l| l.trim_end_matches([' ', '\t', '\u{3000}'])).collect();
    let trimmed = trimmed.join("\n");
    replace_lines(&mut doc, range, &source, &trimmed, |_, _, col| col);
    Ok(())
}

/// 行の数を変えない置き換え。カーソルは同じ行に残す。桁は `column(前の行, 後の行, 前の桁)`。
fn replace_lines(
    doc: &mut Doc<'_>,
    range: Range<usize>,
    source: &str,
    with: &str,
    column: impl Fn(&str, &str, usize) -> usize,
) {
    if source == with {
        return;
    }
    let cursor = doc.cursor();
    if !range.contains(&cursor) && cursor != range.end {
        doc.replace(range, with, EditKind::Paste);
        return;
    }
    let before = &source[..cursor - range.start];
    let line = before.matches('\n').count();
    let col = before.len() - before.rfind('\n').map_or(0, |i| i + 1);
    let start: usize = with.split_inclusive('\n').take(line).map(str::len).sum();
    let (old, new) = (source.split('\n').nth(line), with.split('\n').nth(line));
    let (old, new) = (old.unwrap_or_default(), new.unwrap_or_default());
    let cursor = range.start + start + column(old, new, col).min(new.len());
    doc.replace_to(range, with, EditKind::Paste, cursor);
}

// --- 入れ替え ---

fn swap(c: &mut Context<'_>, step: impl Fn(&mut Doc<'_>)) -> CommandResult {
    let n = c.count();
    c.repeat(n, step);
    Ok(())
}

fn transpose_chars(doc: &mut Doc<'_>) {
    let text = doc.text();
    let at = doc.cursor();
    // 行末では、直前の 2 文字を入れ替える
    let second =
        if matches!(text.char_at(at), None | Some('\n')) { text.prev_grapheme(at) } else { Some(at) };
    let Some(middle) = second else { return };
    let (Some(start), Some(end)) = (text.prev_grapheme(middle), text.next_grapheme(middle)) else { return };
    let swapped = format!("{}{}", text.slice(middle..end), text.slice(start..middle));
    doc.replace_to(start..end, &swapped, EditKind::Paste, end);
}

fn transpose_words(doc: &mut Doc<'_>) {
    let text = doc.text();
    // 2 番目の語は、カーソルから後ろの語。無ければ直前の語
    let end = text.next_word_end(doc.cursor());
    let mut start2 = text.prev_word_start(end);
    let mut end2 = end.min(text.next_word_end(start2));
    if start2 >= end2 {
        return;
    }
    let mut start1 = text.prev_word_start(start2);
    let mut end1 = text.next_word_end(start1);
    if start1 >= start2 || end1 > start2 {
        // 前に語が無ければ、次の語と入れ替える
        let next = text.next_word_end(end2);
        (start1, end1) = (start2, end2);
        (start2, end2) = (text.prev_word_start(next), next);
    }
    if start1 >= end1 || end1 > start2 || start2 >= end2 {
        return;
    }
    let swapped =
        format!("{}{}{}", text.slice(start2..end2), text.slice(end1..start2), text.slice(start1..end1));
    doc.replace_to(start1..end2, &swapped, EditKind::Paste, end2);
}

fn transpose_lines(doc: &mut Doc<'_>) {
    let text = doc.text();
    let line = text.line_of(doc.cursor());
    if line == 0 {
        return;
    }
    let (previous, current) = (text.line_range(line - 1), text.line_range(line));
    let swapped = format!("{}\n{}", text.slice(current.clone()), text.slice(previous.clone()));
    let cursor = if current.end < text.len() { current.end + 1 } else { current.end };
    doc.replace_to(previous.start..current.end, &swapped, EditKind::Paste, cursor);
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
    let count = c.count().max(0) as usize;
    let mut doc = c.doc();
    if let Some(range) = doc.selection().filter(|_| dwim) {
        let copy = doc.text().slice(range.clone()).repeat(count);
        doc.replace_to(range.end..range.end, &copy, EditKind::Paste, range.end + copy.len());
        return Ok(());
    }
    let line = doc.cursor_line();
    let copy = format!("\n{}", doc.text().slice(line.clone())).repeat(count);
    let cursor = doc.cursor();
    doc.replace_to(line.end..line.end, &copy, EditKind::Paste, cursor + copy.len());
    Ok(())
}

// --- 大文字と小文字 ---

fn capitalize(s: &str) -> String {
    let start = s.find(char::is_alphanumeric).unwrap_or(s.len());
    let mut rest = s[start..].chars();
    let first: String = rest.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    format!("{}{first}{}", &s[..start], rest.as_str().to_lowercase())
}

fn change_case(c: &mut Context<'_>, change: impl Fn(&str) -> String) -> CommandResult {
    let n = c.count();
    c.repeat(n, |doc| {
        let range = doc.cursor()..doc.text().next_word_end(doc.cursor());
        let changed = change(&doc.text().slice(range.clone()));
        let end = range.start + changed.len();
        doc.replace_to(range, &changed, EditKind::Paste, end);
    });
    Ok(())
}

// --- 行 ---

/// 選択範囲がかかっている行。最後の行の先頭で終わる選択は、その行を含めない。
fn selected_lines(doc: &Doc<'_>) -> Option<Range<usize>> {
    let range = doc.selection()?;
    let text = doc.text();
    let first = text.line_of(range.start);
    let last = text.line_of(range.end);
    let last = if last > first && text.line_start(last) == range.end { last - 1 } else { last };
    Some(first..last + 1)
}

fn comment(c: &mut Context<'_>, whole_lines: bool) -> CommandResult {
    let count = c.count();
    let mut doc = c.doc();
    let language = doc.buffer.language;
    let (open, close) = match (language.line_comment, language.block_comment) {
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
    let range = doc.text().line_start(lines.start)..doc.text().line_range(lines.end - 1).end;
    let source = doc.text().slice(range.clone()).into_owned();
    let content = || source.split('\n').filter(|l| !l.trim().is_empty());
    let uncomment = content().next().is_some() && content().all(|l| is_commented(l, open, close));
    let changed: Vec<String> = source
        .split('\n')
        .map(|line| {
            if line.trim().is_empty() && lines.len() > 1 {
                line.to_owned()
            } else if uncomment {
                strip_comment(line, open, close)
            } else {
                let (indent, body) = line.split_at(line.len() - line.trim_start().len());
                close.map_or(format!("{indent}{open} {body}"), |c| format!("{indent}{open} {body} {c}"))
            }
        })
        .collect();
    let changed = changed.join("\n");
    // 印の前なら動かず、後ろなら文字に付いて動く
    let follow = |old: &str, new: &str, col: usize| {
        let indent = old.len() - old.trim_start().len();
        let grown = new.len() as isize
            - old.len() as isize
            - close.map_or(0, |c| c.len() as isize + 1) * if uncomment { -1 } else { 1 };
        if old == new || col <= indent { col } else { col.saturating_add_signed(grown).max(indent) }
    };
    doc.transaction(|doc| {
        replace_lines(doc, range, &source, &changed, follow);
        if whole_lines {
            // 続けて押すとブロックを進めるよう、次の行へ移る
            let target = if count < 0 { lines.start.saturating_sub(1) } else { lines.end.min(last - 1) };
            let at = doc.text().line_start(target);
            doc.set_cursor(at);
        }
    });
    Ok(())
}

fn is_commented(line: &str, open: &str, close: Option<&str>) -> bool {
    let body = line.trim();
    body.starts_with(open) && close.is_none_or(|c| body.ends_with(c))
}

fn strip_comment(line: &str, open: &str, close: Option<&str>) -> String {
    let (indent, body) = line.split_at(line.len() - line.trim_start().len());
    let Some(body) = body.strip_prefix(open) else { return line.to_owned() };
    let body = body.strip_prefix(' ').unwrap_or(body);
    let body = match close.and_then(|c| body.trim_end().strip_suffix(c)) {
        Some(inner) => inner.strip_suffix(' ').unwrap_or(inner),
        None => body,
    };
    format!("{indent}{body}")
}

fn sort_lines(c: &mut Context<'_>) -> CommandResult {
    let reverse = matches!(c.prefix, Some(Prefix::Universal(_)));
    let mut doc = c.doc();
    let lines = selected_lines(&doc).ok_or("The mark is not set now, or the region is empty.")?;
    let range = doc.text().line_start(lines.start)..doc.text().line_range(lines.end - 1).end;
    let source = doc.text().slice(range.clone()).into_owned();
    let mut sorted: Vec<_> = source.split('\n').collect();
    sorted.sort_unstable();
    if reverse {
        sorted.reverse();
    }
    doc.replace(range, &sorted.join("\n"), EditKind::Paste);
    Ok(())
}

// --- 動的補完 ---

/// 続けて押したときに、次の候補へ移るための控え。
#[derive(Debug)]
pub(crate) struct Dabbrev {
    buffer: BufferId,
    start: usize,
    /// 今入っている候補の長さ。
    len: usize,
    candidates: Vec<String>,
    next: usize,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn dabbrev(c: &mut Context<'_>) -> CommandResult {
    let buffer = c.editor.view().buffer;
    let cursor = c.doc().cursor();
    let continued = c.follows(&["dabbrev-expand"]);
    let mut state = match c.editor.dabbrev.take() {
        Some(s) if continued && s.buffer == buffer && s.start + s.len == cursor => s,
        _ => {
            let doc = c.doc();
            let line = doc.cursor_line();
            let before = doc.text().slice(line.start..cursor);
            let word = &before[before.trim_end_matches(is_word_char).len()..];
            if word.is_empty() {
                return Err("No dynamic expansion found".into());
            }
            let candidates = nearby_words(doc.text(), cursor, word);
            Dabbrev { buffer, start: cursor - word.len(), len: word.len(), candidates, next: 0 }
        }
    };
    let Some(word) = state.candidates.get(state.next).cloned() else {
        return Err(if state.next == 0 {
            "No dynamic expansion found"
        } else {
            "No further dynamic expansion found"
        }
        .into());
    };
    let mut doc = c.doc();
    doc.replace_to(state.start..cursor, &word, EditKind::Paste, state.start + word.len());
    state.len = word.len();
    state.next += 1;
    c.editor.dabbrev = Some(state);
    Ok(())
}

/// `prefix` で始まる近くの語。前の近い順、続いて後ろの近い順。
fn nearby_words(text: &Text, cursor: usize, prefix: &str) -> Vec<String> {
    let before = text.slice(text.floor(cursor.saturating_sub(DABBREV_SCAN_BYTES))..cursor - prefix.len());
    let after = text.slice(cursor..text.floor((cursor + DABBREV_SCAN_BYTES).min(text.len())));
    let mut found: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // カーソルに続く語の残りは候補にしない
    let after = after.trim_start_matches(is_word_char);
    let words = before.split(|c| !is_word_char(c)).rev().chain(after.split(|c| !is_word_char(c)));
    for word in words {
        if word.len() > prefix.len() && word.starts_with(prefix) && seen.insert(word.to_owned()) {
            found.push(word.to_owned());
        }
    }
    found
}
