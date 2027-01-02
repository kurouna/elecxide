use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::{FIELD, NO_REGION, NONE};
use transform::expand;

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("set-mark-command", "Set the mark, or pop it with a prefix argument", FIELD, |c| {
        if c.prefix.is_some() { pop_mark(c) } else { set_mark(c) }
    }),
    CommandSpec::new("pop-mark-command", "Go back to where the mark was set before", FIELD, pop_mark),
    CommandSpec::new("exchange-point-and-mark", "Swap point and mark", FIELD, exchange),
    CommandSpec::new("mark-whole-buffer", "Select the whole buffer", FIELD, |c| {
        let mut doc = c.doc();
        doc.push_mark();
        let end = doc.len();
        doc.set_mark(end);
        doc.set_cursor(0);
        Ok(())
    }),
    CommandSpec::new("expand-region", "Select the next larger unit around point", NONE, |c| resize(c, true)),
    CommandSpec::new("contract-region", "Undo the last expand-region", NONE, |c| resize(c, false)),
    CommandSpec::new("count-words-region", "Count lines, words, and characters in the region", NONE, |c| {
        let range = c.doc().selection().ok_or(NO_REGION)?;
        count(c, "Region", range)
    }),
    CommandSpec::new("count-words-buffer", "Count lines, words, and characters in the buffer", NONE, |c| {
        let range = 0..c.doc().len();
        count(c, "Buffer", range)
    }),
    CommandSpec::new("what-cursor-position", "Show the character at point and its position", NONE, position),
];

fn set_mark(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let message = if doc.region().is_some_and(|r| r.is_empty()) {
        doc.clear_mark();
        "Mark deactivated"
    } else {
        let at = doc.cursor();
        doc.set_mark(at);
        "Mark set"
    };
    c.echo(message);
    Ok(())
}

fn pop_mark(c: &mut Context<'_>) -> CommandResult {
    if c.doc().pop_mark() { Ok(()) } else { Err("Mark ring empty".into()) }
}

/// 選択を広げる、または広げる前に戻す。負の前置引数で逆になる。
fn resize(c: &mut Context<'_>, wider: bool) -> CommandResult {
    if !c.follows(&["expand-region", "contract-region"]) {
        c.editor.features.expanded.clear();
    }
    let wider = wider == (c.count() >= 0);
    for _ in 0..c.count().unsigned_abs() {
        let doc = c.doc();
        let now = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
        let next = if wider { expand(doc.text(), now.clone()) } else { c.editor.features.expanded.pop() };
        let Some(next) = next else { break };
        let is_first = wider && c.editor.features.expanded.is_empty();
        if wider {
            c.editor.features.expanded.push(now);
        }
        let mut doc = c.doc();
        doc.clear_mark();
        if !next.is_empty() {
            // 続けて広げる途中の範囲は、後で戻る所としては積まない
            if is_first {
                doc.set_mark(next.start);
            }
            doc.view.mark = Some(next.start);
            doc.view.selecting.get_or_insert_default();
        }
        doc.set_cursor(next.end);
    }
    Ok(())
}

fn exchange(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let mark = doc.view.mark().ok_or("No mark set in this buffer")?;
    let cursor = doc.cursor();
    doc.set_cursor(mark);
    doc.view.mark = Some(cursor);
    doc.view.selecting.get_or_insert_default();
    Ok(())
}

fn count(c: &mut Context<'_>, what: &str, range: std::ops::Range<usize>) -> CommandResult {
    let text = c.doc().text().clone();
    let content = text.slice(range.clone());
    let mut words = 0;
    let mut at = range.start;
    while at < range.end {
        let end = text.next_word_end(at);
        if end <= at
            || text.prev_word_start(end) >= range.end
            || !content[at - range.start..end.min(range.end) - range.start].chars().any(char::is_alphanumeric)
        {
            break;
        }
        words += 1;
        at = end;
    }
    let lines = content.lines().count();
    let chars = content.chars().count();
    c.echo(format!("{what} has {lines} lines, {words} words, and {chars} characters."));
    Ok(())
}

fn position(c: &mut Context<'_>) -> CommandResult {
    let doc = c.doc();
    let (text, at) = (doc.text(), doc.cursor());
    let chars = |range| text.chunks(range).map(|s| s.chars().count()).sum::<usize>();
    let (point, total) = (chars(0..at) + 1, chars(0..text.len()));
    let message = match text.char_at(at) {
        Some(ch) => format!("Char: {} (U+{:04X}) point={point} of {total}", ch.escape_debug(), ch as u32),
        None => format!("point={point} of {total} (EOB)"),
    };
    c.echo(message);
    Ok(())
}
