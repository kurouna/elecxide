use constants::display::PAGE_OVERLAP_ROWS;
use text::{Text, byte_at_column, column_at_byte};

use super::{FIELD, NONE, TRANSPARENT, VERTICAL, prompt};
use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Prefix, Source};
use crate::display::{self, Rows, Screen};
use crate::host::TextMeasure;
use crate::window::layout::WindowId;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("forward-char", "Move point right one character", FIELD, |c| chars(c, 1)),
    CommandSpec::new("backward-char", "Move point left one character", FIELD, |c| chars(c, -1)),
    CommandSpec::new("next-line", "Move point down one line", VERTICAL.union(FIELD), |c| lines(c, 1)),
    CommandSpec::new("previous-line", "Move point up one line", VERTICAL.union(FIELD), |c| lines(c, -1)),
    CommandSpec::new("next-logical-line", "Move point down one unwrapped line", FIELD, |c| {
        logical_lines(c, 1)
    }),
    CommandSpec::new("previous-logical-line", "Move point up one unwrapped line", FIELD, |c| {
        logical_lines(c, -1)
    }),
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
        Source::Text("number"),
        |_| "Goto line: ".into(),
    )
    .check(check_number)]),
    CommandSpec::new("goto-char", "Go to a character position", NONE, goto_char).args(&[ArgSpec::new(
        Source::Text("number"),
        |_| "Goto char: ".into(),
    )
    .check(check_number)]),
    CommandSpec::new("move-to-column", "Go to a column of this line", NONE, |c| {
        let column = usize::try_from(prompt::number(c.arg(0))?.saturating_sub(1)).unwrap_or(0);
        let tab_width = c.editor.settings().tab_width;
        let mut doc = c.doc();
        let line = doc.text().line_range(doc.text().line_of(doc.cursor()));
        let at = line.start + byte_at_column(&doc.text().slice(line), column, tab_width);
        doc.set_cursor(at);
        Ok(())
    })
    .args(&[ArgSpec::new(Source::Text("number"), |_| "Move to column: ".into()).check(check_number)]),
];

fn check_number(_: &Ask<'_>, typed: String) -> Result<String, String> {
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

fn moved(moved: usize, rows: i64) -> CommandResult {
    if moved == 0 && rows != 0 {
        return Err(if rows > 0 { "End of buffer" } else { "Beginning of buffer" }.into());
    }
    Ok(())
}

fn lines(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let n = c.count() * direction;
    moved(c.on_screen(|rows, view| display::move_rows(rows, view, n)), n)
}

/// 折り返しによらず、行を単位に動く。横の位置は行頭からの桁で保つ。
fn logical_lines(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let n = c.count() * direction;
    let tab = c.editor.settings().tab_width;
    let mut doc = c.doc();
    let text = doc.text();
    let at = text.line_col(doc.cursor());
    let to = at.line.saturating_add_signed(n as isize).min(text.line_count() - 1);
    let column = column_at_byte(&text.line(at.line), at.col, tab);
    let cursor = text.line_start(to) + byte_at_column(&text.line(to), column, tab);
    doc.set_cursor(cursor);
    moved(to.abs_diff(at.line), n)
}

/// 引数があれば、その数 − 1 だけ行を移ってから端へ行く。`visual-line-mode` では段の端。
fn line_edge(c: &mut Context<'_>, start: bool) -> CommandResult {
    let down = c.count() - 1;
    if c.doc().buffer.visual_line {
        c.on_screen(|rows, view| {
            let (row, _) = rows.walk(&rows.row_at(view.cursor), down);
            view.cursor = if start { row.range.start } else { rows.end_of(&row) };
        });
        return Ok(());
    }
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

fn page_rows(screen: &Screen) -> i64 {
    (screen.rows as i64 - PAGE_OVERLAP_ROWS as i64).max(1)
}

fn page(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let n = c.number();
    let (rows, done) = c.on_screen(|rows, view| {
        let n = n.unwrap_or(page_rows(&rows.screen)) * direction;
        let done = display::move_rows(rows, view, n);
        if done > 0 {
            // 画面の中でのカーソルの高さを保つ
            view.top = display::clamp(rows, rows.step(view.top, n as f64));
        }
        (n, done)
    });
    moved(done, rows)
}

fn other(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let window: WindowId = c.editor.windows.neighbor(1);
    if window == c.editor.windows.active() {
        return Err("No other window to scroll".into());
    }
    let host: &dyn TextMeasure = c.host;
    let screen = c.editor.screen(window, host);
    let n = c.number().unwrap_or(page_rows(&screen)) * direction;
    if let Some(view) = c.editor.windows.view_mut(window) {
        let rows = Rows::new(c.editor.buffers[view.buffer].text(), screen, host);
        view.top = display::clamp(&rows, rows.step(view.top, n as f64));
        // 選んだときに画面が戻らないよう、カーソルも見える所へ連れて行く
        display::pull_cursor(&rows, view);
    }
    Ok(())
}

/// 引数なしは中央、0 以上は上から数えた段、負は下から。
fn recenter(c: &mut Context<'_>) -> CommandResult {
    let n = c.number();
    c.on_screen(|rows, view| {
        let last = (rows.screen.rows as i64 - 1).max(0);
        let row = match n {
            None => last / 2,
            Some(n) if n >= 0 => n.min(last),
            Some(n) => (last + 1 + n).max(0),
        };
        let cursor = Rows::anchor(&rows.row_at(view.cursor));
        view.top = display::clamp(rows, rows.step(cursor, -row as f64));
    });
    Ok(())
}

fn goto_line(c: &mut Context<'_>) -> CommandResult {
    let n = prompt::number(c.arg(0))?;
    let mut doc = c.doc();
    doc.push_mark();
    let line = usize::try_from(n.saturating_sub(1)).unwrap_or(0).min(doc.text().line_count() - 1);
    let at = doc.text().line_start(line);
    doc.set_cursor(at);
    Ok(())
}

/// 1 から始まる文字の番号。
fn goto_char(c: &mut Context<'_>) -> CommandResult {
    let mut left = usize::try_from(prompt::number(c.arg(0))?.saturating_sub(1)).unwrap_or(0);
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
