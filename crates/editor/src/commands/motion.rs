use constants::display::PAGE_OVERLAP_ROWS;
use text::Text;

use super::{FIELD, NONE, TRANSPARENT, VERTICAL, prompt};
use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Prefix, Source};
use crate::display;
use crate::layout::WindowId;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("forward-char", "Move point right one character", FIELD, |c| chars(c, 1)),
    CommandSpec::new("backward-char", "Move point left one character", FIELD, |c| chars(c, -1)),
    CommandSpec::new("next-line", "Move point down one line", VERTICAL.union(FIELD), |c| lines(c, 1)),
    CommandSpec::new("previous-line", "Move point up one line", VERTICAL.union(FIELD), |c| lines(c, -1)),
    CommandSpec::new("beginning-of-line", "Move point to the start of the line", FIELD, |c| {
        line_edge(c, true)
    }),
    CommandSpec::new("end-of-line", "Move point to the end of the line", FIELD, |c| line_edge(c, false)),
    CommandSpec::new(
        "back-to-indentation",
        "Move point to the first non-blank character",
        FIELD,
        indentation,
    ),
    CommandSpec::new("word-forward", "Move point to the end of the word", FIELD, |c| words(c, 1)),
    CommandSpec::new("word-backward", "Move point to the start of the word", FIELD, |c| words(c, -1)),
    CommandSpec::new("forward-sentence", "Move point to the end of the sentence", FIELD, |c| sentences(c, 1)),
    CommandSpec::new("backward-sentence", "Move point to the start of the sentence", FIELD, |c| {
        sentences(c, -1)
    }),
    CommandSpec::new("beginning-of-buffer", "Move point to the start of the buffer", FIELD, |c| {
        edge(c, true)
    }),
    CommandSpec::new("end-of-buffer", "Move point to the end of the buffer", FIELD, |c| edge(c, false)),
    CommandSpec::new("scroll-up-command", "Scroll down one page", VERTICAL, |c| page(c, 1)),
    CommandSpec::new("scroll-down-command", "Scroll up one page", VERTICAL, |c| page(c, -1)),
    CommandSpec::new("scroll-other-window", "Scroll the other pane down one page", TRANSPARENT, |c| {
        other(c, 1)
    }),
    CommandSpec::new("scroll-other-window-down", "Scroll the other pane up one page", TRANSPARENT, |c| {
        other(c, -1)
    }),
    CommandSpec::new("recenter", "Put the cursor line in the middle of the pane", NONE, recenter),
    CommandSpec::new("goto-line", "Go to a line number", NONE, goto_line).args(&[ArgSpec::new(
        Source::Text,
        |_, _| "Goto line: ".into(),
    )
    .check(check_number)]),
    CommandSpec::new("goto-char", "Go to a character position", NONE, goto_char).args(&[ArgSpec::new(
        Source::Text,
        |_, _| "Goto char: ".into(),
    )
    .check(check_number)]),
];

fn check_number(_: &crate::editor::Editor, _: &[String], typed: String) -> Result<String, String> {
    prompt::number(&typed).map(|n| n.to_string())
}

/// `n` 回、または進めなくなるまで動かす。動けなければ端に着いたことを知らせる。
fn steps(c: &mut Context<'_>, n: i64, step: impl Fn(&Text, usize, bool) -> Option<usize>) -> CommandResult {
    let forward = n > 0;
    let mut doc = c.doc();
    let mut at = doc.cursor();
    let mut stuck = false;
    for _ in 0..n.unsigned_abs() {
        match step(doc.text(), at, forward).filter(|next| *next != at) {
            Some(next) => at = next,
            None => {
                stuck = true;
                break;
            }
        }
    }
    doc.set_cursor(at);
    if stuck { Err(if forward { "End of buffer" } else { "Beginning of buffer" }.into()) } else { Ok(()) }
}

fn chars(c: &mut Context<'_>, direction: i64) -> CommandResult {
    steps(c, c.count() * direction, |t, at, fwd| if fwd { t.next_grapheme(at) } else { t.prev_grapheme(at) })
}

fn words(c: &mut Context<'_>, direction: i64) -> CommandResult {
    steps(c, c.count() * direction, |t, at, fwd| {
        Some(if fwd { t.next_word_end(at) } else { t.prev_word_start(at) })
    })
}

fn sentences(c: &mut Context<'_>, direction: i64) -> CommandResult {
    steps(c, c.count() * direction, |t, at, fwd| {
        Some(if fwd { t.next_sentence_end(at) } else { t.prev_sentence_start(at) })
    })
}

fn lines(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let rows = c.count() * direction;
    let host = &*c.host;
    let doc = c.editor.doc();
    let moved = display::move_rows(doc.buffer.text(), doc.view, rows, host);
    if moved == 0 && rows != 0 {
        return Err(if rows > 0 { "End of buffer" } else { "Beginning of buffer" }.into());
    }
    Ok(())
}

/// 引数があれば、その数 − 1 だけ行を移ってから端へ行く。
fn line_edge(c: &mut Context<'_>, start: bool) -> CommandResult {
    let down = c.count() - 1;
    let mut doc = c.doc();
    let text = doc.text();
    let line = text.line_of(doc.cursor()).saturating_add_signed(down as isize).min(text.line_count() - 1);
    let range = text.line_range(line);
    doc.set_cursor(if start { range.start } else { range.end });
    Ok(())
}

pub(super) fn indentation_end(text: &Text, line: usize) -> usize {
    let range = text.line_range(line);
    let content = text.slice(range.clone());
    range.start + (content.len() - content.trim_start().len())
}

fn indentation(c: &mut Context<'_>) -> CommandResult {
    let mut doc = c.doc();
    let at = indentation_end(doc.text(), doc.text().line_of(doc.cursor()));
    doc.set_cursor(at);
    Ok(())
}

/// 端へ飛び、元の位置をマークに残す。数の引数は、端から何割の行か。
fn edge(c: &mut Context<'_>, start: bool) -> CommandResult {
    let tenths = c.prefix.map(|p| if let Prefix::Number(n) = p { n.clamp(0, 10) as usize } else { 0 });
    let mut doc = c.doc();
    if !doc.view.is_mark_active() {
        doc.push_mark();
    }
    let text = doc.text();
    let at = match tenths {
        Some(n) if n > 0 => {
            let lines = text.line_count() * n / 10;
            text.line_start(if start { lines } else { text.line_count() - lines }.min(text.line_count() - 1))
        }
        _ if start => 0,
        _ => text.len(),
    };
    doc.set_cursor(at);
    Ok(())
}

fn page(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let active = c.editor.windows.active();
    let page = (c.editor.rows_of(active) as i64 - PAGE_OVERLAP_ROWS as i64).max(1);
    let rows = c.number().unwrap_or(page) * direction;
    let visible = c.editor.rows_of(active);
    let host = &*c.host;
    let doc = c.editor.doc();
    let text = doc.buffer.text();
    let top = display::top(text, doc.view) + rows as f64;
    if display::move_rows(text, doc.view, rows, host) == 0 && rows != 0 {
        return Err(if rows > 0 { "End of buffer" } else { "Beginning of buffer" }.into());
    }
    // 画面の中でのカーソルの高さを保つ
    display::set_top(text, doc.view, top, visible);
    Ok(())
}

fn other(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let window: WindowId = c.editor.windows.neighbor(1);
    if window == c.editor.windows.active() {
        return Err("No other window to scroll".into());
    }
    let visible = c.editor.rows_of(window);
    let page = (visible as i64 - PAGE_OVERLAP_ROWS as i64).max(1);
    let rows = c.number().unwrap_or(page) * direction;
    if let Some(view) = c.editor.windows.view_mut(window) {
        let text = c.editor.buffers[&view.buffer].text();
        let top = display::top(text, view) + rows as f64;
        display::set_top(text, view, top, visible);
        // 選んだときに画面が戻らないよう、カーソルも見える所へ連れて行く
        let first = display::top(text, view).ceil() as usize;
        let last = (first + visible as usize).saturating_sub(1).max(first);
        let line = text.line_of(view.cursor);
        if line != line.clamp(first, last) {
            view.cursor = text.line_start(line.clamp(first, last).min(text.line_count() - 1));
        }
    }
    Ok(())
}

/// 引数なしは中央、0 以上は上から数えた行、負は下から。
fn recenter(c: &mut Context<'_>) -> CommandResult {
    let rows = c.editor.rows_of(c.editor.windows.active());
    let last = (rows as i64 - 1).max(0);
    let row = match c.number() {
        None => last / 2,
        Some(n) if n >= 0 => n.min(last),
        Some(n) => (last + 1 + n).max(0),
    };
    let doc = c.doc();
    let text = doc.buffer.text();
    let line = text.line_of(doc.view.cursor) as f64;
    display::set_top(text, doc.view, line - row as f64, rows);
    Ok(())
}

fn goto_line(c: &mut Context<'_>) -> CommandResult {
    let n = prompt::number(c.arg(0))?;
    let mut doc = c.doc();
    doc.push_mark();
    let line = usize::try_from(n - 1).unwrap_or(0).min(doc.text().line_count() - 1);
    let at = doc.text().line_start(line);
    doc.set_cursor(at);
    Ok(())
}

/// 1 から始まる文字の番号。
fn goto_char(c: &mut Context<'_>) -> CommandResult {
    let mut left = usize::try_from(prompt::number(c.arg(0))? - 1).unwrap_or(0);
    let mut doc = c.doc();
    doc.push_mark();
    let mut at = 0;
    for chunk in doc.text().chunks(0..doc.len()) {
        match chunk.char_indices().nth(left) {
            Some((byte, _)) => {
                at += byte;
                break;
            }
            None => {
                left -= chunk.chars().count();
                at += chunk.len();
            }
        }
    }
    doc.set_cursor(at);
    Ok(())
}
