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
    .args(&[ArgSpec::new(Source::Text(""), |_| "Avy: ".into()).pause(JUMP_PAUSE)]),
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
fn places(c: &mut Context<'_>, query: &str) -> Vec<Place> {
    let pattern = Pattern::literal(&query.to_lowercase(), false);
    let is_word = query.chars().nth(1).is_some();
    let mut places = Vec::new();
    for window in c.editor.frame(c.host).windows {
        let Some(id) = c.editor.windows.view(window.id).map(|v| v.buffer) else { continue };
        let Some(buffer) = c.editor.buffers.get_mut(id) else { continue };
        let mut found = Vec::new();
        for row in &window.rows {
            let start = buffer.text().line_start(row.line) + row.start;
            let matches = pattern.matches_in(&row.text).map(|m| start + m.start);
            found.extend(matches.filter(|at| !is_word || buffer.text().word_range_at(*at).start == *at));
        }
        found.truncate(JUMP_MAX_PLACES);
        places.extend(found.into_iter().map(|at| Place {
            window: window.id,
            buffer: id,
            at: buffer.marker(at),
        }));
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
        // 選択の途中なら、選択を伸ばす
        if !doc.view.is_mark_active() {
            doc.push_mark();
        }
        doc.set_cursor(place.at.at());
    }
}
