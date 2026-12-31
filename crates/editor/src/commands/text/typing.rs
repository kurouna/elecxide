//! 文字と改行の入力。括弧の補完と自動の字下げもここで決める。

use std::ops::Range;

use text::normalize_newlines;
use transform::{NextItem, break_line, indentation, newline_indent, next_item};

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source, repeated};
use crate::commands::EDITS_FIELD;
use crate::model::doc::{Doc, Point};
use crate::model::language::Blocks;
use crate::model::undo::EditKind;

/// 打った文字を入れる。キーには割り当てず、文字の入力から直接呼ぶ。
pub(crate) static SELF_INSERT: CommandSpec =
    CommandSpec::new("self-insert-command", "Insert the character you type", EDITS_FIELD, self_insert)
        .args(&[ArgSpec::new(Source::Text(""), |_| String::new())]);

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
    let s = normalize_newlines(c.arg(0).to_owned());
    let (pairs, overwrite) = (c.editor.settings().electric_pair, c.editor.keyboard.overwrite);
    let options = c.editor.settings();
    let is_filling = options.auto_fill && c.editor.mode.prompt().is_none();
    let fill = is_filling.then_some((options.wrap_column, options.tab_width));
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
    match fill {
        Some(fill) => doc.transaction(|doc| {
            doc.replace_to(range, &s, kind, end);
            auto_fill(doc, fill);
        }),
        None => doc.replace_to(range, &s, kind, end),
    }
    Ok(())
}

/// カーソルのある行が幅を越えていれば折る。
fn auto_fill(doc: &mut Doc<'_>, (column, tab_width): (usize, usize)) {
    let line = doc.text().line_of(doc.cursor());
    let edits = break_line(doc.text(), line, column, tab_width);
    doc.edit(&edits, EditKind::Paste, Point::After);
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

/// カーソルが、中身の無い対の間にあれば、その対。
pub(super) fn empty_pair(doc: &Doc<'_>) -> Option<Range<usize>> {
    let (text, at) = (doc.text(), doc.cursor());
    let (open, close) = (text.char_before(at)?, text.char_at(at)?);
    (close_of(open) == Some(close)).then(|| at - open.len_utf8()..at + close.len_utf8())
}

/// Markdown の箇条書きの中なら、次の項目を始めるか、中身の無い項目を消して終える。
fn continue_list(doc: &mut Doc<'_>) -> bool {
    if doc.buffer.language.name != "Markdown" || doc.selection().is_some() {
        return false;
    }
    let (line, at) = (doc.cursor_line(), doc.cursor());
    let text = doc.text().slice(line.clone()).into_owned();
    match next_item(&text, at - line.start) {
        Some(NextItem::Start(head)) => {
            // 後ろの空白は、次の項目の印に続けない
            let after = &text[at - line.start..];
            let blanks = after.len() - after.trim_start_matches([' ', '\t']).len();
            let inserted = format!("\n{head}");
            doc.replace_to(at..at + blanks, &inserted, EditKind::Paste, at + inserted.len());
        }
        Some(NextItem::End) => doc.replace_to(line.clone(), "", EditKind::Paste, line.start),
        None => return false,
    }
    true
}

/// 改行を入れる。`indent` なら、括弧の段に合わせて字下げする。でなければ、箇条書きを続ける。
pub(in crate::commands) fn newline(c: &mut Context<'_>, indent: bool) -> CommandResult {
    if !indent && c.prefix.is_none() && continue_list(&mut c.doc()) {
        return Ok(());
    }
    let count = c.count();
    let tab_width = c.editor.settings().tab_width;
    let electric = c.editor.settings().electric_pair;
    let indent = indent || c.editor.settings().electric_indent;
    let mut doc = c.doc();
    let range = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
    let text = doc.text();
    let empty_pair = range.is_empty() && empty_pair(&doc).is_some();
    let (mut to, mut inner, mut closing) = (range.end, String::new(), String::new());
    if indent {
        let line = text.line_start(text.line_of(range.start));
        let after = text.slice(range.end..text.line_range(text.line_of(range.end)).end);
        let language = doc.buffer.language;
        let colon = language.blocks == Blocks::Colons;
        let indents =
            newline_indent(&text.slice(line..range.start), &after, language.dialect, colon, tab_width);
        (inner, closing) = (indents.inner, indents.closing);
        // 後ろの行の空白と二重にしない
        to += if inner.is_empty() { 0 } else { indentation(&after).len() };
    }
    if electric && count == 1 && empty_pair {
        let cursor = range.start + 1 + inner.len();
        doc.replace_to(range, &format!("\n{inner}\n{closing}"), EditKind::Paste, cursor);
        return Ok(());
    }
    let inserted = repeated("\n", count)? + if count > 0 { &inner } else { "" };
    let end = range.start + inserted.len();
    doc.replace_to(range.start..to, &inserted, EditKind::Paste, end);
    Ok(())
}
