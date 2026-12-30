use constants::editing::MAX_YANK_REPEAT;
use text::{Direction, Pattern, normalize_newlines};

use super::{EDITS_FIELD, KILLS, NO_REGION};
use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Prefix, Source, Traits, repeated};
use crate::model::buffer::BufferId;
use crate::model::kill_ring::KillSide;
use crate::model::marker::Span;

/// 本文は変えないが、続けて実行すると 1 つにつながる。
const SAVES: Traits = Traits::FIELD.union(Traits::KILLS);

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("kill-line", "Kill to the end of the line", KILLS, kill_line),
    CommandSpec::new("kill-whole-line", "Kill the whole line, including the newline", KILLS, kill_whole_line),
    CommandSpec::new("kill-region", "Kill the region", KILLS, kill_region),
    CommandSpec::new("kill-ring-save", "Copy the region, or the current line", Traits::FIELD, copy_region),
    CommandSpec::new("kill-line-save", "Copy to the end of the line", SAVES, copy_line),
    CommandSpec::new("kill-word", "Kill to the end of the word", KILLS, |c| kill_words(c, 1)),
    CommandSpec::new("backward-kill-word", "Kill to the start of the word", KILLS, |c| kill_words(c, -1)),
    CommandSpec::new("kill-sentence", "Kill to the end of the sentence", KILLS, kill_sentence),
    CommandSpec::new("zap-to-char", "Kill through the next occurrence of a character", KILLS, |c| {
        zap(c, true)
    })
    .args(&[ArgSpec::new(Source::Char, |_, _| "Zap to char: ".into())]),
    CommandSpec::new("zap-up-to-char", "Kill up to the next occurrence of a character", KILLS, |c| {
        zap(c, false)
    })
    .args(&[ArgSpec::new(Source::Char, |_, _| "Zap up to char: ".into())]),
    CommandSpec::new("yank", "Insert the last kill", EDITS_FIELD, yank),
    CommandSpec::new("yank-pop", "Replace the yanked text with an earlier kill", EDITS_FIELD, yank_pop),
];

/// 引数なしは行末まで (行末なら改行を)、0 は行頭まで、`n` は `n` 行、負は後ろ向き。
///
/// `visual-line-mode` の引数なしは段の終わりまで。
fn kill_line(c: &mut Context<'_>) -> CommandResult {
    let n = c.number();
    if n.is_none() && c.doc().buffer.visual_line {
        let row = c.on_screen(|rows, view| {
            let row = rows.row_at(view.cursor);
            row.wraps().then_some(view.cursor..row.range.end)
        });
        if let Some(range) = row {
            c.kill(range, KillSide::After);
            return Ok(());
        }
    }
    let doc = c.doc();
    let text = doc.text();
    let at = doc.cursor();
    let line = text.line_of(at);
    let range = text.line_range(line);
    let last = text.line_count();
    let (target, side) = match n {
        None if at == range.end => (text.next_grapheme(at).unwrap_or(at), KillSide::After),
        None => (range.end, KillSide::After),
        Some(0) => (range.start, KillSide::Before),
        Some(n) if n > 0 => {
            let to = line + n as usize;
            (if to < last { text.line_start(to) } else { text.len() }, KillSide::After)
        }
        Some(n) => (text.line_start(line.saturating_add_signed(n as isize)), KillSide::Before),
    };
    if target == at {
        return Err(if side == KillSide::After { "End of buffer" } else { "Beginning of buffer" }.into());
    }
    c.kill(at.min(target)..at.max(target), side);
    Ok(())
}

fn kill_whole_line(c: &mut Context<'_>) -> CommandResult {
    let n = c.count().max(0) as usize;
    let doc = c.doc();
    let text = doc.text();
    let line = text.line_of(doc.cursor());
    let end = if line + n < text.line_count() { text.line_start(line + n) } else { text.len() };
    let start = text.line_start(line);
    c.kill(start..end, KillSide::After);
    Ok(())
}

fn kill_region(c: &mut Context<'_>) -> CommandResult {
    match c.doc().selection() {
        Some(range) => c.kill(range, KillSide::After),
        None if c.editor.options.kill_region_dwim => return kill_words(c, -1),
        None => return Err(NO_REGION.into()),
    }
    Ok(())
}

/// 選択が無ければ今の行を写す。
fn copy_region(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let (range, message) = match doc.selection() {
        Some(range) => (range, "Copied to kill ring"),
        None => {
            let line = doc.cursor_line();
            (line.start..doc.text().next_grapheme(line.end).unwrap_or(line.end), "Copied current line")
        }
    };
    doc.clear_mark();
    c.save_kill(range, KillSide::After);
    c.echo(message);
    Ok(())
}

fn copy_line(c: &mut Context<'_>) -> CommandResult {
    let doc = c.doc();
    let range = doc.cursor()..doc.cursor_line().end;
    c.save_kill(range, KillSide::After);
    c.echo("Copied to kill ring");
    Ok(())
}

fn kill_words(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let n = c.count() * direction;
    let doc = c.doc();
    let from = doc.cursor();
    let mut to = from;
    for _ in 0..n.unsigned_abs() {
        to = if n > 0 { doc.text().next_word_end(to) } else { doc.text().prev_word_start(to) };
    }
    let side = if n > 0 { KillSide::After } else { KillSide::Before };
    c.kill(from.min(to)..from.max(to), side);
    Ok(())
}

fn kill_sentence(c: &mut Context<'_>) -> CommandResult {
    let doc = c.doc();
    let range = doc.cursor()..doc.text().next_sentence_end(doc.cursor());
    c.kill(range, KillSide::After);
    Ok(())
}

/// `n` 番目の文字まで消す。負なら後ろ向き。`through` は、その文字も含める。
fn zap(c: &mut Context<'_>, through: bool) -> CommandResult {
    let n = c.count();
    let target = c.arg(0).to_owned();
    let pattern = Pattern::literal(&target, true);
    let doc = c.doc();
    let (text, from) = (doc.text(), doc.cursor());
    let direction = if n < 0 { Direction::Backward } else { Direction::Forward };
    let mut at = from;
    let mut found = None;
    for _ in 0..n.unsigned_abs() {
        found = match direction {
            Direction::Forward => pattern.find_forward(text, at),
            Direction::Backward => pattern.find_backward(text, at),
        };
        let Some(m) = &found else { return Err(format!("Search failed: \"{target}\"")) };
        at = if direction == Direction::Forward { m.end } else { m.start };
    }
    let Some(m) = found else { return Ok(()) };
    let (range, side) = match (direction, through) {
        (Direction::Forward, true) => (from..m.end, KillSide::After),
        (Direction::Forward, false) => (from..m.start, KillSide::After),
        (Direction::Backward, true) => (m.start..from, KillSide::Before),
        (Direction::Backward, false) => (m.end..from, KillSide::Before),
    };
    c.kill(range, side);
    Ok(())
}

/// `C-u` だけなら入れた文字の前にカーソルを残し、数なら繰り返す。
fn yank(c: &mut Context<'_>) -> CommandResult {
    if c.editor.options.clipboard_integration
        && let Some(outside) = c.host.clipboard().map(normalize_newlines)
        && c.editor.kill_ring.current() != Some(&outside)
    {
        c.editor.kill_ring.push(&outside);
    }
    let times = match c.prefix {
        Some(Prefix::Number(n)) => n.max(0),
        _ => 1,
    };
    if times > MAX_YANK_REPEAT {
        return Err(format!("Yank limited to {MAX_YANK_REPEAT} repeats (requested {times})"));
    }
    let stay = matches!(c.prefix, Some(Prefix::Universal(_)));
    let kill = c.editor.kill_ring.current().ok_or("Kill ring is empty")?.to_owned();
    insert_kill(c, &repeated(&kill, times)?, stay);
    Ok(())
}

/// 最後に貼り付けた所。`M-y` がここを入れ替える。
#[derive(Debug)]
pub(crate) struct Yank {
    buffer: BufferId,
    at: Span,
    /// 貼り付けの undo の番号。入れ替えも、この 1 回にまとめる。
    group: u64,
}

fn insert_kill(c: &mut Context<'_>, kill: &str, stay: bool) {
    let in_field = c.editor.mode.prompt().is_some();
    let kill = if in_field { kill.replace('\n', " ") } else { kill.to_owned() };
    let mut doc = c.doc();
    let range = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
    let start = range.start;
    let end = start + kill.len();
    if !stay {
        doc.push_mark();
    }
    let group = doc.buffer.history.next_id();
    let at = doc.replace_span(range, &kill, if stay { start } else { end });
    let buffer = doc.view.buffer;
    c.editor.last_yank = Some(Yank { buffer, at, group });
}

fn yank_pop(c: &mut Context<'_>) -> CommandResult {
    if !c.follows(&["yank", "yank-pop"]) {
        return Err("Previous command was not a yank".into());
    }
    let last = c.editor.last_yank.take();
    let doc = c.doc();
    let (buffer, cursor) = (doc.view.buffer, doc.cursor());
    let is_there = |y: &Yank| y.buffer == buffer && [y.at.range().start, y.at.range().end].contains(&cursor);
    let mut yank = last.filter(is_there).ok_or("Cursor moved after yank")?;
    let kill = c.editor.kill_ring.rotate().ok_or("Kill ring is empty")?.to_owned();
    let mut doc = c.doc();
    let range = yank.at.range();
    let end = range.start + kill.len();
    let is_latest = doc.buffer.history.next_id() == yank.group + 1;
    yank.at = doc.replace_span(range, &kill, end);
    // 間にほかの編集が入っていれば、それを巻き込まない
    if is_latest {
        doc.buffer.history.merge_since(yank.group);
    }
    yank.group = doc.buffer.history.next_id() - 1;
    c.editor.last_yank = Some(yank);
    c.echo("Yank Pop");
    Ok(())
}
