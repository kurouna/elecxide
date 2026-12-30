//! 近くの語からの補完。

use constants::editing::DABBREV_SCAN_BYTES;
use text::Text;

use super::EDITS;
use crate::command::{CommandResult, CommandSpec, Context};
use crate::model::buffer::BufferId;
use crate::model::marker::Span;

pub(super) const COMMANDS: &[CommandSpec] =
    &[CommandSpec::new("dabbrev-expand", "Complete the word from words nearby", EDITS, dabbrev)];

/// 続けて押したときに、次の候補へ移るための控え。
#[derive(Debug)]
pub(crate) struct Dabbrev {
    buffer: BufferId,
    /// 今入っている候補。
    word: Span,
    candidates: Vec<String>,
    next: usize,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn dabbrev(c: &mut Context<'_>) -> CommandResult {
    let continued = c.follows(&["dabbrev-expand"]);
    let last = c.editor.features.dabbrev.take();
    let mut doc = c.doc();
    let (buffer, cursor) = (doc.view.buffer, doc.cursor());
    let mut state = match last {
        Some(s) if continued && s.buffer == buffer && s.word.range().end == cursor => s,
        _ => {
            let line = doc.cursor_line();
            let before = doc.text().slice(line.start..cursor);
            let prefix = &before[before.trim_end_matches(is_word_char).len()..];
            if prefix.is_empty() {
                return Err("No dynamic expansion found".into());
            }
            let candidates = nearby_words(doc.text(), cursor, prefix);
            let word = cursor - prefix.len()..cursor;
            Dabbrev { buffer, word: doc.buffer.span(word), candidates, next: 0 }
        }
    };
    let Some(word) = state.candidates.get(state.next) else {
        return Err(if state.next == 0 {
            "No dynamic expansion found"
        } else {
            "No further dynamic expansion found"
        }
        .into());
    };
    let range = state.word.range();
    let end = range.start + word.len();
    state.word = doc.replace_span(range, word, end);
    state.next += 1;
    c.editor.features.dabbrev = Some(state);
    Ok(())
}

/// `prefix` で始まる近くの語。前の近い順、続いて後ろの近い順。
fn nearby_words(text: &Text, cursor: usize, prefix: &str) -> Vec<String> {
    let before = text.slice(text.floor(cursor.saturating_sub(DABBREV_SCAN_BYTES))..cursor - prefix.len());
    let after = text.slice(cursor..text.floor((cursor + DABBREV_SCAN_BYTES).min(text.len())));
    let mut found: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // カーソルに続く語の残りは候補にしない
    let after = after.trim_start_matches(is_word_char);
    let words = before.split(|c| !is_word_char(c)).rev().chain(after.split(|c| !is_word_char(c)));
    for word in words {
        if word.len() > prefix.len() && word.starts_with(prefix) && seen.insert(word.to_owned()) {
            found.push(word.to_owned());
        }
    }
    found
}
