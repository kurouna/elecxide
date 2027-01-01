use std::ops::Range;

use constants::display::SUMMARY_CHARS;
use constants::editing::MAX_YANK_REPEAT;
use text::{Direction, Pattern, Text, shorten};
use transform::insert_rectangle;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Prefix, Source, Traits, repeated};
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::commands::text::rectangle;
use crate::commands::{EDITS_FIELD, KILLS, NO_REGION, NONE};
use crate::model::buffer::BufferId;
use crate::model::doc::Point;
use crate::model::kill_ring::{Kill, KillSide};
use crate::model::listing::{Page, Target};
use crate::model::marks::{Marker, Span};
use crate::model::undo::EditKind;
use crate::model::view::Shape;
use crate::window::windows::Edge;

/// 一覧から選んで入れる。
const INSERTS: Traits = Traits::EDITS.union(Traits::INTERNAL).union(Traits::TEXT);

/// 本文は変えないが、続けて実行すると 1 つにつながる。
const SAVES: Traits = Traits::FIELD.union(Traits::KILLS);

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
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
    .args(&[ArgSpec::new(Source::Char, |_| "Zap to char: ".into())]),
    CommandSpec::new("zap-up-to-char", "Kill up to the next occurrence of a character", KILLS, |c| {
        zap(c, false)
    })
    .args(&[ArgSpec::new(Source::Char, |_| "Zap up to char: ".into())]),
    CommandSpec::new("yank", "Insert the last kill", EDITS_FIELD, yank),
    CommandSpec::new("yank-pop", "Replace the yanked text with an earlier kill", EDITS_FIELD, yank_pop),
    CommandSpec::new("browse-kill-ring", "Show or hide the kill ring", NONE, |c| panel::toggle(c, &RING)),
    CommandSpec::new("insert-kill", "Insert a chosen kill", INSERTS, |c| {
        let kill = c.editor.kill_ring.numbered().find(|(n, _)| n.to_string() == c.arg(0));
        let kill = kill.map(|(_, k)| k.clone()).ok_or("The kill is no longer in the kill ring")?;
        insert(c, &kill, 1, false).map(drop)
    })
    .args(&[ArgSpec::new(Source::Text(""), |_| "Kill number: ".into()).latin()]),
];

pub(in crate::commands) const RING: PanelSpec = PanelSpec {
    name: "kill-ring",
    title: "Kill Ring",
    edge: Edge::Right,
    body: Body::List(ListSpec {
        layer: None,
        stamp: |e| vec![e.kill_ring.version()],
        build: |e| {
            let mut page = Page::default();
            for (number, kill) in e.kill_ring.numbered() {
                let line = summary(&kill.text);
                page.line(&line, [], Some(Target::Run { name: "insert-kill", arg: number.to_string() }));
            }
            page.or_note("Kill ring is empty")
        },
        follow: panel::STAYS,
    }),
};

/// 長い文字を 1 行で見せる。初めの空でない行と、残りの行数。
pub(in crate::commands) fn summary(text: &str) -> String {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("(blank)").trim();
    let shown = shorten(first, SUMMARY_CHARS);
    match text.trim_end().lines().count().saturating_sub(1) {
        0 => shown,
        more => format!("{shown}  (+{more})"),
    }
}

/// 引数なしは行末まで (行末なら改行を)、0 は行頭まで、`n` は `n` 行、負は後ろ向き。
///
/// `visual-line-mode` の引数なしは段の終わりまで。
fn rest_of_line(c: &mut Context<'_>) -> Result<(Range<usize>, KillSide), String> {
    let n = c.number();
    if n.is_none() && c.doc().buffer.visual_line {
        let row = c.on_screen(|rows, view| {
            let row = rows.row_at(view.cursor);
            row.wraps().then(|| view.cursor..rows.next_start(&row))
        });
        if let Some(range) = row {
            return Ok((range, KillSide::After));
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
    if target == at && n != Some(0) {
        return Err(if side == KillSide::After { "End of buffer" } else { "Beginning of buffer" }.into());
    }
    Ok((at.min(target)..at.max(target), side))
}

fn kill_line(c: &mut Context<'_>) -> CommandResult {
    let (range, side) = rest_of_line(c)?;
    c.kill(range, side);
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
    if c.doc().view.is_rectangle() {
        return rectangle::kill(c);
    }
    match c.doc().selection() {
        Some(range) => c.kill(range, KillSide::After),
        None if c.editor.settings().kill_region_dwim && !c.doc().view.is_mark_active() => {
            return kill_words(c, -1);
        }
        None => return Err(NO_REGION.into()),
    }
    Ok(())
}

/// 選択が無ければ今の行を写す。
fn copy_region(c: &mut Context<'_>) -> CommandResult {
    if c.doc().view.is_rectangle() {
        return rectangle::copy(c);
    }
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

/// `kill-line` で消えるものを、消さずに写す。
fn copy_line(c: &mut Context<'_>) -> CommandResult {
    let (range, side) = rest_of_line(c)?;
    c.save_kill(range, side);
    c.echo("Copied to kill ring");
    Ok(())
}

/// 数の分だけ、単語や文を消す。負なら後ろ向き。
fn kill_units(
    c: &mut Context<'_>,
    direction: i64,
    next: impl Fn(&Text, usize) -> usize,
    prev: impl Fn(&Text, usize) -> usize,
) -> CommandResult {
    let n = c.count() * direction;
    let doc = c.doc();
    let from = doc.cursor();
    let mut to = from;
    for _ in 0..n.unsigned_abs() {
        to = if n > 0 { next(doc.text(), to) } else { prev(doc.text(), to) };
    }
    let side = if n > 0 { KillSide::After } else { KillSide::Before };
    c.kill(from.min(to)..from.max(to), side);
    Ok(())
}

fn kill_words(c: &mut Context<'_>, direction: i64) -> CommandResult {
    kill_units(c, direction, Text::next_word_end, Text::prev_word_start)
}

fn kill_sentence(c: &mut Context<'_>) -> CommandResult {
    kill_units(c, 1, Text::next_sentence_end, Text::prev_sentence_start)
}

/// `n` 番目の文字まで消す。負なら後ろ向き。`through` は、その文字も含める。
fn zap(c: &mut Context<'_>, through: bool) -> CommandResult {
    let n = c.count();
    let target = c.arg(0).to_owned();
    let pattern = Pattern::literal(&target, true);
    let doc = c.doc();
    let (text, from) = (doc.text(), doc.cursor());
    let direction = if n < 0 { Direction::Backward } else { Direction::Forward };
    // 手前までなら、隣の文字は数えない。数えると、何も消えずに止まる
    let beside = if n < 0 { text.prev_grapheme(from) } else { text.next_grapheme(from) };
    let mut at = beside.filter(|_| !through).unwrap_or(from);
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
    c.import_kill();
    let times = match c.prefix {
        Some(Prefix::Number(n)) => n.max(0),
        _ => 1,
    };
    if times > MAX_YANK_REPEAT {
        return Err(format!("Yank limited to {MAX_YANK_REPEAT} repeats (requested {times})"));
    }
    let stay = matches!(c.prefix, Some(Prefix::Universal(_)));
    let kill = c.editor.kill_ring.current().ok_or("Kill ring is empty")?.clone();
    let yank = insert(c, &kill, times, stay)?;
    c.editor.features.yank = Some(yank);
    Ok(())
}

/// 最後に貼り付けた所。`M-y` がここを入れ替える。
#[derive(Debug)]
pub(crate) struct Yank {
    buffer: BufferId,
    /// 入れた文字。矩形なら行ごとに離れている。
    places: Vec<Span>,
    start: Marker,
    /// 貼り付けた後のカーソル。
    cursor: Marker,
    /// 貼ったところからパスを始め直したなら、貼る前に入っていたもの。入れ替えるときは、これに戻してから貼る。
    before: Option<String>,
    /// 貼り付けの undo の番号。入れ替えも、この 1 回にまとめる。
    group: u64,
}

/// カーソルの所へ入れる。選んでいれば置き換える。`stay` なら、カーソルは前に残る。
pub(in crate::commands) fn insert(
    c: &mut Context<'_>,
    kill: &Kill,
    times: i64,
    stay: bool,
) -> Result<Yank, String> {
    let tab_width = c.editor.settings().tab_width;
    let is_field = c.editor.mode.prompt().is_some();
    let rows = if kill.shape == Shape::Rectangle && !is_field {
        // 繰り返すときは横に並べる
        kill.text.split('\n').map(|row| repeated(row, times)).collect::<Result<_, _>>()?
    } else {
        let text = repeated(&kill.text, times)?;
        vec![if is_field { text.replace('\n', " ") } else { text }]
    };
    let mut doc = c.doc();
    let selected = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
    let start = selected.start;
    if !stay {
        doc.push_mark();
    }
    let group = doc.buffer.history.next_id();
    let places = doc.attempt(|doc| {
        doc.replace_to(selected, "", EditKind::Paste, start);
        let (edits, end) = match rows.as_slice() {
            [text] => (vec![(start..start, text.clone())], start + text.len()),
            rows => {
                let rows: Vec<_> = rows.iter().map(String::as_str).collect();
                insert_rectangle(doc.text(), start, &rows, tab_width)?
            }
        };
        Ok::<_, String>(doc.insert_spans(&edits, if stay { start } else { end }))
    })?;
    let prompt = c.editor.mode.prompt_mut().zip(places.first());
    let before = prompt.and_then(|(mb, pasted)| mb.start_over(pasted.range()));
    let doc = c.doc();
    let group = if before.is_some() { doc.buffer.history.next_id() - 1 } else { group };
    let cursor = doc.cursor();
    let (start, cursor) = (doc.buffer.marker(start), doc.buffer.marker(cursor));
    Ok(Yank { buffer: doc.view.buffer, places, start, cursor, before, group })
}

fn yank_pop(c: &mut Context<'_>) -> CommandResult {
    if !c.follows(&["yank", "yank-pop"]) {
        return Err("Previous command was not a yank".into());
    }
    let last = c.editor.features.yank.take();
    let doc = c.doc();
    let (buffer, cursor) = (doc.view.buffer, doc.cursor());
    let last =
        last.filter(|y| y.buffer == buffer && y.cursor.at() == cursor).ok_or("Cursor moved after yank")?;
    let kill = c.editor.kill_ring.rotate().ok_or("Kill ring is empty")?.clone();
    let mut doc = c.doc();
    let next = doc.buffer.history.next_id();
    let (old, start): (Vec<_>, _) = match &last.before {
        Some(before) => (vec![(0..doc.text().len(), before.as_str())], before.len()),
        None => (last.places.iter().map(|at| (at.range(), "")).collect(), last.start.at()),
    };
    doc.edit(&old, EditKind::Paste, Point::At(start));
    let mut yank = match insert(c, &kill, 1, false) {
        Ok(yank) => yank,
        Err(reason) => {
            // 前に貼り付けたものは、消したままにしない
            c.doc().take_back();
            return Err(reason);
        }
    };
    let doc = c.doc();
    // 間にほかの編集が入っていれば、それを巻き込まない
    let first = if next == last.group + 1 { last.group } else { next };
    doc.buffer.history.merge_since(first);
    yank.group = doc.buffer.history.next_id() - 1;
    c.editor.features.yank = Some(yank);
    c.echo("Yank Pop");
    Ok(())
}
