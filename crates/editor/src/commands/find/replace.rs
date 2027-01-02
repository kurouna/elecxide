use std::ops::Range;

use text::{Pattern, normalize_newlines};

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source};
use crate::commands::{EDITS, EDITS_REGION, INTERNAL, NO_REGION};
use crate::editor::Editor;
use crate::input::mode::Mode;
use crate::model::doc::Point;
use crate::model::undo::EditKind;
use crate::search::replace::{QueryReplace, Template, asked_name, replace_all};

const RECTANGLE: &str = "A rectangle is selected; select ordinary text to replace in it";

const FROM_TO: &[ArgSpec] = &[
    ArgSpec::new(Source::Text("replace"), |_| "Replace string: ".into()).check(not_empty),
    ArgSpec::new(Source::Text("replace"), |ask| format!("Replace {} with: ", ask.args[0])),
];
const REGEXP_FROM_TO: &[ArgSpec] = &[
    ArgSpec::new(Source::Text("replace"), |_| "Query replace regexp: ".into()).check(|ask, typed| {
        let typed = not_empty(ask, typed)?;
        Pattern::regexp(&typed, false).map_err(|e| e.to_string())?;
        Ok(typed)
    }),
    ArgSpec::new(Source::Text("replace"), |ask| format!("Query replace regexp {} with: ", ask.args[0]))
        .check(|ask, typed| {
            let pattern = Pattern::regexp(&ask.args[0], false).map_err(|e| e.to_string())?;
            Template::parse(&typed, pattern.groups())?;
            Ok(typed)
        }),
];

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("query-replace", "Replace a string, asking each time", EDITS, |c| query(c, false))
        .args(FROM_TO),
    CommandSpec::new("query-replace-regexp", "Replace a regexp, asking each time", EDITS, |c| query(c, true))
        .args(REGEXP_FROM_TO),
    CommandSpec::new("replace-string", "Replace a string from point to the end", EDITS, |c| {
        let range = c.doc().cursor()..c.doc().len();
        replace(c, range)
    })
    .args(FROM_TO),
    CommandSpec::new("replace-string-buffer", "Replace a string in the whole buffer", EDITS, |c| {
        let range = 0..c.doc().len();
        replace(c, range)
    })
    .args(FROM_TO),
    CommandSpec::new("replace-string-region", "Replace a string in the region", EDITS_REGION, |c| {
        let range = c.doc().selection().ok_or(NO_REGION)?;
        replace(c, range)
    })
    .requires(|e| {
        let is_rectangle = e.windows.focused_view().is_rectangle();
        if is_rectangle { Err(RECTANGLE.into()) } else { Ok(()) }
    })
    .args(FROM_TO),
    CommandSpec::new("query-replace-yes", "Replace this match", INTERNAL, |c| answer(c, true, true)),
    CommandSpec::new("query-replace-no", "Skip this match", INTERNAL, |c| answer(c, false, true)),
    CommandSpec::new("query-replace-last", "Replace this match and stop", INTERNAL, |c| {
        answer(c, true, false)
    }),
    CommandSpec::new("query-replace-all", "Replace all remaining matches", INTERNAL, all),
    CommandSpec::new("query-replace-quit", "Stop replacing", INTERNAL, |c| {
        finish(c);
        Ok(())
    }),
];

fn not_empty(_: &Ask<'_>, typed: String) -> Result<String, String> {
    if typed.is_empty() { Err("Type the text to replace".into()) } else { Ok(typed) }
}

/// 範囲の一致をすべて置き換え、カーソルを範囲の終わりへ移す。
fn replace(c: &mut Context<'_>, range: Range<usize>) -> CommandResult {
    let from = c.arg(0).to_owned();
    let pattern = Pattern::literal(&from, c.editor.settings().case_sensitive_search);
    let template = Template::literal(c.arg(1));
    let end = range.end;
    let mut doc = c.doc();
    let edits = replace_all(doc.text(), range, &pattern, &template);
    let count = edits.len();
    if count == 0 {
        return Err(format!("No matches found for \"{from}\" in the requested range."));
    }
    // 元の位置には `C-u C-SPC` で戻れる
    doc.push_mark();
    let grown = edits.iter().map(|(_, with)| with.len()).sum::<usize>();
    let shrunk = edits.iter().map(|(at, _)| at.len()).sum::<usize>();
    doc.edit(&edits, EditKind::Paste, Point::At(end + grown - shrunk));
    c.echo(format!("Replaced {count} occurrences for \"{from}\"."));
    Ok(())
}

fn query(c: &mut Context<'_>, regexp: bool) -> CommandResult {
    let (from, to) = (c.arg(0).to_owned(), normalize_newlines(c.arg(1).to_owned()));
    let case_sensitive = c.editor.settings().case_sensitive_search;
    let (pattern, template) = if regexp {
        let pattern = Pattern::regexp(&from, case_sensitive).map_err(|e| e.to_string())?;
        let template = Template::parse(&to, pattern.groups())?;
        (pattern, template)
    } else {
        (Pattern::literal(&from, case_sensitive), Template::literal(&to))
    };
    let mut doc = c.doc();
    let (at, asked) = QueryReplace::find(doc.text(), &pattern, &template, doc.cursor(), false)
        .ok_or(format!("No matches found for \"{from}\" in the requested range."))?;
    doc.push_mark();
    doc.clear_mark();
    doc.set_cursor(at.end);
    let (from, to) = (asked_name(&from), asked_name(&to));
    let label = format!("Query replacing {from} with {to}: (y, n, !, ., q) ");
    let at = doc.buffer.span(at);
    c.editor.mode =
        Mode::Replace(Box::new(QueryReplace { pattern, template, label, at, asked, done: 0, sweep: None }));
    Ok(())
}

fn answer(c: &mut Context<'_>, yes: bool, go_on: bool) -> CommandResult {
    let Some(mut session) = c.editor.mode.take_replace() else { return Ok(()) };
    if session.sweep.is_some() {
        c.editor.sweep_answer(session, yes, go_on);
        return Ok(());
    }
    let mut doc = c.doc();
    let from = session.at.range().end;
    let next = QueryReplace::find(doc.text(), &session.pattern, &session.template, from, true);
    let next = next.filter(|_| go_on);
    // 置き換えで、次の一致の動く先
    let mut moved = from;
    if yes && let Some(at) = session.current(doc.text()) {
        let to = at.start + session.asked.with.len();
        doc.break_undo();
        doc.replace_to(at, &session.asked.with, EditKind::Paste, to);
        if doc.accepted() {
            moved = to;
            session.done += 1;
        }
    }
    let is_over = next.is_none();
    if let Some((at, asked)) = next {
        let at = at.start - from + moved..at.end - from + moved;
        doc.set_cursor(at.end);
        session.at = doc.buffer.span(at);
        session.asked = asked;
    }
    c.editor.mode = Mode::Replace(Box::new(session));
    if is_over {
        finish(c);
    }
    Ok(())
}

/// 残りは 1 回の編集にまとめる。undo も 1 回で戻る。
fn all(c: &mut Context<'_>) -> CommandResult {
    let Some(mut session) = c.editor.mode.take_replace() else { return Ok(()) };
    if session.sweep.is_some() {
        c.editor.sweep_rest(session, false);
        return Ok(());
    }
    let mut doc = c.doc();
    let range = session.at.range().start..doc.len();
    let edits = replace_all(doc.text(), range, &session.pattern, &session.template);
    if let Some((last, _)) = edits.last() {
        doc.set_cursor(last.end);
    }
    doc.edit(&edits, EditKind::Paste, Point::After);
    session.done += if doc.accepted() { edits.len() } else { 0 };
    c.editor.mode = Mode::Replace(Box::new(session));
    finish(c);
    Ok(())
}

fn finish(c: &mut Context<'_>) {
    c.editor.finish_replace();
}

impl Editor {
    /// 問い合わせ置換の途中なら終えて、置き換えた数を知らせる。
    pub(crate) fn finish_replace(&mut self) {
        let Some(session) = self.mode.take_replace() else { return };
        match session.sweep {
            Some(sweep) => self.finish_sweep(&sweep),
            None => self.echo(format!("Replaced {} occurrences", session.done)),
        }
    }
}
