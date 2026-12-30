use super::{FIELD, NONE};
use crate::command::{CommandResult, CommandSpec, Context};

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("set-mark-command", "Set the mark, or pop it with a prefix argument", FIELD, set_mark),
    CommandSpec::new("exchange-point-and-mark", "Swap point and mark", FIELD, exchange),
    CommandSpec::new("mark-whole-buffer", "Select the whole buffer", FIELD, |c| {
        let mut doc = c.doc();
        doc.push_mark();
        let end = doc.len();
        doc.set_mark(end);
        doc.set_cursor(0);
        Ok(())
    }),
    CommandSpec::new("count-words-region", "Count lines, words, and characters in the region", NONE, |c| {
        let range = c.doc().selection().ok_or("The mark is not set now, or the region is empty.")?;
        count(c, "Region", range)
    }),
    CommandSpec::new("count-words-buffer", "Count lines, words, and characters in the buffer", NONE, |c| {
        let range = 0..c.doc().len();
        count(c, "Buffer", range)
    }),
    CommandSpec::new("what-cursor-position", "Show the character at point and its position", NONE, position),
];

fn set_mark(c: &mut Context<'_>) -> CommandResult {
    let pop = c.prefix.is_some();
    let mut doc = c.doc();
    if pop {
        return if doc.pop_mark() { Ok(()) } else { Err("Mark ring empty".into()) };
    }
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

fn exchange(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let mark = doc.view.mark().ok_or("No mark set in this buffer")?;
    let cursor = doc.cursor();
    doc.set_cursor(mark);
    doc.view.mark = Some(cursor);
    doc.view.mark_active = true;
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
