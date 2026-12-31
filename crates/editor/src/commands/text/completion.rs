//! 近くの語からの補完。`M-/` で入れるものと、打ちながら薄く見せるものは、同じ候補になる。

use constants::editing::{COMPLETION_PREFIX_MIN, COMPLETION_SCAN_BYTES};
use text::Text;

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::EDITS;
use crate::editor::Editor;
use crate::model::buffer::BufferId;
use crate::model::layer::Layer;
use crate::model::marks::Span;

/// 続きが見えている間のキー。
pub(in crate::commands) const LAYER: Layer = Layer("completion-preview");

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("dabbrev-expand", "Complete the word from words nearby", EDITS, dabbrev),
    CommandSpec::new("completion-preview-insert", "Accept the completion shown at the cursor", EDITS, accept),
];

/// 続きを出すきっかけになるコマンド。
const TYPING: &[&str] = &["self-insert-command", "backward-delete-char"];

/// 続けて押したときに、次の候補へ移るための控え。
#[derive(Debug)]
pub(crate) struct Dabbrev {
    buffer: BufferId,
    /// 今入っている候補。
    word: Span,
    candidates: Vec<String>,
    next: usize,
}

/// 打っている語の、まだ打っていない続き。
#[derive(Debug)]
pub(crate) struct Suggestion {
    buffer: BufferId,
    seq: u64,
    at: usize,
    rest: String,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// カーソルの前の、語の打ちかけ。
fn prefix_at(text: &Text, cursor: usize) -> String {
    let line = text.line_start(text.line_of(cursor));
    let from = text.floor(line.max(cursor.saturating_sub(COMPLETION_SCAN_BYTES)));
    let before = text.slice(from..cursor);
    before[before.trim_end_matches(is_word_char).len()..].to_owned()
}

fn dabbrev(c: &mut Context<'_>) -> CommandResult {
    let continued = c.follows(&["dabbrev-expand"]);
    let last = c.editor.features.dabbrev.take();
    let mut doc = c.doc();
    let (buffer, cursor) = (doc.view.buffer, doc.cursor());
    let mut state = match last {
        Some(s) if continued && s.buffer == buffer && s.word.range().end == cursor => s,
        _ => {
            let prefix = prefix_at(doc.text(), cursor);
            if prefix.is_empty() {
                return Err("No dynamic expansion found".into());
            }
            let candidates = Nearby::new(doc.text(), cursor, &prefix).unique();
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

fn accept(c: &mut Context<'_>) -> CommandResult {
    let rest = c.editor.suggestion().ok_or("No completion is shown")?.to_owned();
    let mut doc = c.doc();
    doc.insert(doc.cursor(), &rest);
    Ok(())
}

impl Editor {
    /// 打った後なら、続きを探しておく。ほかのコマンドの後なら消す。
    pub(crate) fn suggest_after(&mut self, command: &CommandSpec) {
        let is_wanted = self.settings().completion_preview
            && self.mode.is_edit()
            && TYPING.contains(&command.name)
            // マクロの途中では見えないので探さない
            && self.keyboard.steps.is_empty();
        self.features.suggestion = if is_wanted { self.find_suggestion() } else { None };
    }

    fn find_suggestion(&self) -> Option<Suggestion> {
        let (view, buffer) = (self.view(), self.buffer());
        let (text, at) = (buffer.text(), view.cursor);
        if text.char_at(at).is_some_and(is_word_char) {
            return None;
        }
        let prefix = prefix_at(text, at);
        prefix.chars().nth(COMPLETION_PREFIX_MIN - 1)?;
        let rest = Nearby::new(text, at, &prefix).next()?[prefix.len()..].to_owned();
        Some(Suggestion { buffer: view.buffer, seq: buffer.log().seq(), at, rest })
    }

    /// カーソルの所に薄く見せる続き。
    pub(crate) fn suggestion(&self) -> Option<&str> {
        let suggestion = self.features.suggestion.as_ref()?;
        let view = self.view();
        let is_current = suggestion.buffer == view.buffer
            && suggestion.at == view.cursor
            && suggestion.seq == self.buffer().log().seq();
        let is_free = self.mode.is_edit() && !view.is_mark_active() && self.keyboard.preedit.text.is_empty();
        (is_current && is_free).then_some(&suggestion.rest)
    }

    /// 続きが見えている間だけ効くキー。
    pub(crate) fn suggestion_layer(&self) -> Option<Layer> {
        self.suggestion().map(|_| LAYER)
    }
}

/// 打ちかけで始まる近くの語。前の近い順、続いて後ろの近い順。同じ語も繰り返し出る。
struct Nearby<'a> {
    prefix: &'a str,
    /// カーソルより前の、まだ見ていない所。
    before: String,
    /// カーソルより後ろと、次に見る位置。
    after: (String, usize),
}

impl<'a> Nearby<'a> {
    fn new(text: &Text, cursor: usize, prefix: &'a str) -> Self {
        let from = text.floor(cursor.saturating_sub(COMPLETION_SCAN_BYTES)).min(cursor - prefix.len());
        let to = text.floor((cursor + COMPLETION_SCAN_BYTES).min(text.len()));
        let after = text.slice(cursor..to).into_owned();
        // カーソルに続く語の残りは候補にしない
        let start = after.len() - after.trim_start_matches(is_word_char).len();
        Self { prefix, before: text.slice(from..cursor - prefix.len()).into_owned(), after: (after, start) }
    }

    /// `word` が打ちかけより長く、打ちかけで始まるか。
    fn fits(&self, word: &str) -> bool {
        word.len() > self.prefix.len() && word.starts_with(self.prefix)
    }

    fn unique(self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        self.filter(|word| seen.insert(word.clone())).collect()
    }
}

impl Iterator for Nearby<'_> {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        while let Some(hit) = self.before.rfind(self.prefix) {
            let start = self.before[..hit].trim_end_matches(is_word_char).len();
            let rest = &self.before[start..];
            let word = &rest[..rest.len() - rest.trim_start_matches(is_word_char).len()];
            let found = self.fits(word).then(|| word.to_owned());
            self.before.truncate(start);
            if found.is_some() {
                return found;
            }
        }
        self.before.clear();
        let (after, from) = &self.after;
        let mut from = *from;
        while let Some(hit) = after[from..].find(self.prefix) {
            let hit = from + hit;
            let start = from + after[from..hit].trim_end_matches(is_word_char).len();
            let end = after.len() - after[hit..].trim_start_matches(is_word_char).len();
            from = end;
            if self.fits(&after[start..end]) {
                let word = after[start..end].to_owned();
                self.after.1 = from;
                return Some(word);
            }
        }
        self.after.1 = self.after.0.len();
        None
    }
}
