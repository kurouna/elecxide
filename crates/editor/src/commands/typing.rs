//! 文字と改行の入力。括弧の補完と自動の字下げもここで決める。

use super::{EDITS_FIELD, motion::indentation_end};
use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source, repeated};
use crate::model::doc::Doc;
use crate::model::undo::EditKind;

/// 打った文字を入れる。キーには割り当てず、文字の入力から直接呼ぶ。
pub(crate) static SELF_INSERT: CommandSpec =
    CommandSpec::new("self-insert-command", "Insert the character you type", EDITS_FIELD, self_insert)
        .args(&[ArgSpec::new(Source::Text, |_, _| String::new())]);

const PAIRS: &[(char, char)] = &[
    ('(', ')'),
    ('[', ']'),
    ('{', '}'),
    ('「', '」'),
    ('『', '』'),
    ('（', '）'),
    ('【', '】'),
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
];

enum Pair {
    Insert(char, char),
    Skip(char),
    Wrap(char, char),
}

fn self_insert(c: &mut Context<'_>) -> CommandResult {
    let count = c.count();
    let s = c.arg(0).to_owned();
    let (pairs, overwrite) = (c.editor.options.electric_pair, c.editor.overwrite);
    let mut doc = c.doc();
    if pairs
        && !overwrite
        && count == 1
        && let Some(pair) = single_char(&s).and_then(|ch| electric_pair(&doc, ch))
    {
        apply_pair(&mut doc, pair);
        return Ok(());
    }
    let s = repeated(&s, count)?;
    let at = doc.cursor();
    let range = match doc.selection() {
        Some(selected) => selected,
        None if overwrite && !s.contains('\n') => {
            // 行末を越えては上書きしない
            let end = doc.cursor_line().end;
            let mut to = at;
            for _ in s.chars() {
                to = doc.text().next_grapheme(to).map_or(to, |next| next.min(end));
            }
            at..to
        }
        None => at..at,
    };
    let kind = if range.is_empty() && single_char(&s).is_some() { EditKind::Insert } else { EditKind::Paste };
    let end = range.start + s.len();
    doc.replace_to(range, &s, kind, end);
    Ok(())
}

fn single_char(s: &str) -> Option<char> {
    let mut chars = s.chars();
    chars.next().filter(|_| chars.next().is_none())
}

fn close_of(open: char) -> Option<char> {
    PAIRS.iter().find(|(o, _)| *o == open).map(|(_, c)| *c)
}

fn is_close(c: char) -> bool {
    PAIRS.iter().any(|(_, close)| *close == c)
}

fn electric_pair(doc: &Doc<'_>, c: char) -> Option<Pair> {
    let close = close_of(c);
    if doc.selection().is_some() {
        return close.map(|close| Pair::Wrap(c, close));
    }
    let (before, after) = (doc.text().char_before(doc.cursor()), doc.text().char_at(doc.cursor()));
    if before == Some('\\') {
        return None;
    }
    if is_close(c) && after == Some(c) {
        return Some(Pair::Skip(c));
    }
    let close = close?;
    // すぐ後ろに語があるときは、その語を囲もうとしているとは限らない
    let room = after.is_none_or(|a| a.is_whitespace() || is_close(a) || ",.;:!?、。，．；：！？".contains(a));
    // 語の途中のアポストロフィ (don't) を対にしない
    let quote_in_word = close == c && before.is_some_and(|b| b == c || b.is_alphanumeric() || b == '_');
    (room && !quote_in_word).then_some(Pair::Insert(c, close))
}

fn apply_pair(doc: &mut Doc<'_>, pair: Pair) {
    let at = doc.cursor();
    match pair {
        Pair::Insert(open, close) => {
            doc.replace_to(at..at, &format!("{open}{close}"), EditKind::Paste, at + open.len_utf8());
        }
        Pair::Skip(c) => doc.set_cursor(at + c.len_utf8()),
        Pair::Wrap(open, close) => {
            let Some(range) = doc.selection() else { return };
            let backward = at == range.start;
            let inner = range.start + open.len_utf8()..range.end + open.len_utf8();
            let wrapped = format!("{open}{}{close}", doc.text().slice(range.clone()));
            let (mark, cursor) = if backward { (inner.end, inner.start) } else { (inner.start, inner.end) };
            doc.replace_to(range, &wrapped, EditKind::Paste, cursor);
            doc.set_mark(mark);
        }
    }
}

/// カーソルのある行の字下げ (全角の空白も含む)。カーソルより後ろは含めない。
fn indentation(doc: &Doc<'_>) -> String {
    let line = doc.text().line_of(doc.cursor());
    let start = doc.text().line_start(line);
    let end = indentation_end(doc.text(), line).min(doc.cursor());
    doc.text().slice(start..end).into_owned()
}

/// 改行を入れる。`indent` なら前の行の字下げを引き継ぐ。
pub(super) fn newline(c: &mut Context<'_>, indent: bool) -> CommandResult {
    let count = c.count();
    let tab = " ".repeat(c.editor.options.tab_width);
    let electric = c.editor.options.electric_pair;
    let indent = indent || c.editor.options.electric_indent;
    let mut doc = c.doc();
    let range = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
    let before = doc.text().char_before(range.start);
    let indentation = if indent { indentation(&doc) } else { String::new() };
    let opened = before.is_some_and(|b| "([{「（".contains(b));
    let inner = if indent && opened { format!("{indentation}{tab}") } else { indentation.clone() };
    let empty_pair = range.is_empty()
        && before.and_then(close_of).is_some_and(|c| doc.text().char_at(range.end) == Some(c));
    if electric && count == 1 && empty_pair {
        let cursor = range.start + 1 + inner.len();
        doc.replace_to(range, &format!("\n{inner}\n{indentation}"), EditKind::Paste, cursor);
        return Ok(());
    }
    let inserted = repeated("\n", count)? + if count > 0 { &inner } else { "" };
    let end = range.start + inserted.len();
    doc.replace_to(range, &inserted, EditKind::Paste, end);
    Ok(())
}
