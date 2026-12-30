use std::ops::Range;

use text::Pattern;

use super::{EDITS, TRANSPARENT};
use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::editor::Editor;
use crate::replace::{QueryReplace, Template, replace_all};
use crate::undo::EditKind;

const FROM_TO: &[ArgSpec] = &[
    ArgSpec::new(Source::Text, |_, _| "Replace string: ".into()).check(not_empty),
    ArgSpec::new(Source::Text, |_, args| format!("Replace {} with: ", args[0])),
];
const REGEXP_FROM_TO: &[ArgSpec] = &[
    ArgSpec::new(Source::Text, |_, _| "Query replace regexp: ".into()).check(|e, args, typed| {
        let typed = not_empty(e, args, typed)?;
        Pattern::regexp(&typed, false).map_err(|e| e.to_string())?;
        Ok(typed)
    }),
    ArgSpec::new(Source::Text, |_, args| format!("Query replace regexp {} with: ", args[0])).check(
        |_, args, typed| {
            let pattern = Pattern::regexp(&args[0], false).map_err(|e| e.to_string())?;
            Template::parse(&typed, pattern.groups())?;
            Ok(typed)
        },
    ),
];

pub(super) const COMMANDS: &[CommandSpec] = &[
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
    CommandSpec::new("replace-string-region", "Replace a string in the region", EDITS, |c| {
        let range = c.doc().selection().ok_or("The mark is not set now, or the region is empty.")?;
        replace(c, range)
    })
    .args(FROM_TO),
    CommandSpec::new("query-replace-yes", "Replace this match", TRANSPARENT, |c| answer(c, true, true)),
    CommandSpec::new("query-replace-no", "Skip this match", TRANSPARENT, |c| answer(c, false, true)),
    CommandSpec::new("query-replace-last", "Replace this match and stop", TRANSPARENT, |c| {
        answer(c, true, false)
    }),
    CommandSpec::new("query-replace-all", "Replace all remaining matches", TRANSPARENT, all),
    CommandSpec::new("query-replace-quit", "Stop replacing", TRANSPARENT, |c| {
        finish(c);
        Ok(())
    }),
];

fn not_empty(_: &Editor, _: &[String], typed: String) -> Result<String, String> {
    if typed.is_empty() { Err("Type the text to replace".into()) } else { Ok(typed) }
}

fn replace(c: &mut Context<'_>, range: Range<usize>) -> CommandResult {
    let from = c.arg(0).to_owned();
    let pattern = Pattern::literal(&from, c.editor.options.case_sensitive_search);
    let template = Template::literal(c.arg(1));
    let mut doc = c.doc();
    let (replaced, count) = replace_all(doc.text(), range.clone(), &pattern, &template);
    if count == 0 {
        return Err(format!("No matches found for \"{from}\" in the requested range."));
    }
    let cursor = doc.cursor();
    if range.start <= cursor && cursor <= range.end {
        doc.replace_to(range, &replaced, EditKind::Paste, cursor);
    } else {
        doc.replace(range, &replaced, EditKind::Paste);
    }
    c.echo(format!("Replaced {count} occurrences for \"{from}\"."));
    Ok(())
}

fn query(c: &mut Context<'_>, regexp: bool) -> CommandResult {
    let (from, to) = (c.arg(0).to_owned(), c.arg(1).to_owned());
    let case_sensitive = c.editor.options.case_sensitive_search;
    let (pattern, template) = if regexp {
        let pattern = Pattern::regexp(&from, case_sensitive).map_err(|e| e.to_string())?;
        let template = Template::parse(&to, pattern.groups())?;
        (pattern, template)
    } else {
        (Pattern::literal(&from, case_sensitive), Template::literal(&to))
    };
    let mut doc = c.doc();
    let at = QueryReplace::find(doc.text(), &pattern, doc.cursor(), false)
        .ok_or(format!("No matches found for \"{from}\" in the requested range."))?;
    doc.push_mark();
    doc.clear_mark();
    doc.set_cursor(at.end);
    let label = format!("Query replacing {from} with {to}: (y, n, !, ., q) ");
    c.editor.replacing = Some(QueryReplace { pattern, template, label, at, done: 0 });
    Ok(())
}

fn answer(c: &mut Context<'_>, yes: bool, go_on: bool) -> CommandResult {
    let Some(mut session) = c.editor.replacing.take() else { return Ok(()) };
    let mut doc = c.doc();
    let mut from = session.at.end;
    if yes {
        let with = session.replacement(doc.text());
        from = session.at.start + with.len();
        doc.break_undo();
        doc.replace_to(session.at.start..session.at.end, &with, EditKind::Paste, from);
        session.done += 1;
    }
    let next = QueryReplace::find(doc.text(), &session.pattern, from, true).filter(|_| go_on);
    if let Some(at) = &next {
        doc.set_cursor(at.end);
        session.at = at.clone();
    }
    c.editor.replacing = Some(session);
    if next.is_none() {
        finish(c);
    }
    Ok(())
}

/// 残りは 1 回の置き換えにまとめる。undo も 1 回で戻る。
fn all(c: &mut Context<'_>) -> CommandResult {
    let Some(session) = &mut c.editor.replacing else { return Ok(()) };
    let (start, pattern, template) = (session.at.start, session.pattern.clone(), session.template.clone());
    let mut doc = c.doc();
    let range = start..doc.len();
    let (replaced, count) = replace_all(doc.text(), range.clone(), &pattern, &template);
    let end = start + replaced.len();
    doc.replace_to(range, &replaced, EditKind::Paste, end.min(start + replaced.len()));
    if let Some(session) = &mut c.editor.replacing {
        session.done += count;
    }
    finish(c);
    Ok(())
}

fn finish(c: &mut Context<'_>) {
    if let Some(session) = c.editor.replacing.take() {
        c.echo(format!("Replaced {} occurrences", session.done));
    }
}
