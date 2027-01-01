//! 見えている文字にラベルを付けて飛ぶ (avy)。

use constants::editing::{JUMP_MAX_PLACES, JUMP_PAUSE};
use text::Pattern;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::{INTERNAL, WINDOWS};
use crate::input::mode::Mode;
use crate::search::jump::{Jump, Place};

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("avy-goto-char-timer", "Jump to visible text by typing its label", WINDOWS, |c| {
        let query = c.arg(0).to_owned();
        start(c, &query)
    })
    .args(&[ArgSpec::new(Source::Text(""), |_| "Avy: ".into()).pause(JUMP_PAUSE).latin()]),
    CommandSpec::new("isearch-avy", "Jump to a match by typing its label", INTERNAL, |c| {
        let Some(search) = c.editor.mode.search() else { return Ok(()) };
        if search.regexp {
            return Err("Avy cannot take a regexp search".into());
        }
        let query = search.query.clone();
        c.editor.finish_mode();
        start(c, &query)
    }),
    CommandSpec::new("jump-delete-char", "Delete the last character of the label", INTERNAL, |c| {
        if let Mode::Jump(jump) = &mut c.editor.mode {
            jump.pop();
        }
        Ok(())
    }),
    CommandSpec::new("jump-abort", "Stop jumping", INTERNAL, |c| {
        c.editor.finish_mode();
        Err("Quit".into())
    }),
];

pub(in crate::commands) fn start(c: &mut Context<'_>, query: &str) -> CommandResult {
    if query.is_empty() {
        return Ok(());
    }
    let places = places(c, query);
    if places.is_empty() {
        return Err(format!("Avy: No candidates for '{query}'"));
    }
    c.editor.mode = Mode::Jump(Box::new(Jump::new(places)));
    Ok(())
}

/// 見えている一致。1 文字ならすべて、2 文字以上なら語の先頭だけ。
///
/// 画面の字ではなく、本文を探す。変換中の文字や薄く見せている続きは本文に無く、位置もずれる。
fn places(c: &mut Context<'_>, query: &str) -> Vec<Place> {
    let pattern = Pattern::literal(&query.to_lowercase(), false);
    let is_word = query.chars().nth(1).is_some();
    let mut places = Vec::new();
    for window in c.editor.windows.ids() {
        let ranges = c.editor.with_rows(window, c.host, |rows, view| {
            let top = Some(rows.top(&view.top));
            let count = (view.top.hidden + f64::from(rows.screen.rows)).ceil() as usize;
            let all = std::iter::successors(top, |row| rows.next(row)).take(count);
            all.filter(|row| row.is_text()).map(|row| rows.shown_text(&row, view.cursor)).collect::<Vec<_>>()
        });
        let Some(id) = c.editor.windows.view(window).map(|v| v.buffer) else { continue };
        let Some(buffer) = c.editor.buffers.get_mut(id) else { continue };
        let text = buffer.text();
        let found = ranges.iter().flatten().flat_map(|range| {
            // 前の段から続く一致は、前の段で見つけてある
            let starts = pattern.matches_across(text, range.clone()).into_iter().map(|m| m.start);
            starts.filter(|at| range.contains(at) && (!is_word || text.word_range_at(*at).start == *at))
        });
        let found: Vec<_> = found.take(JUMP_MAX_PLACES).collect();
        places.extend(found.into_iter().map(|at| Place { window, buffer: id, at: buffer.marker(at) }));
    }
    places
}

impl crate::editor::Editor {
    /// ラベルを 1 文字打つ。決まれば飛ぶ。
    pub(crate) fn type_label(&mut self, c: char) {
        let Mode::Jump(jump) = &mut self.mode else { return };
        let Some(place) = jump.push(c) else { return };
        self.finish_mode();
        if self.windows.view(place.window).is_none_or(|v| v.buffer != place.buffer) {
            return;
        }
        self.remember_point();
        self.windows.select(place.window);
        let mut doc = self.doc();
        doc.leave_mark();
        doc.set_cursor(place.at.at());
    }
}
