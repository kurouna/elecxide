//! 変換中の文字と本文。変換そのものは、外の変換エンジンが行う。
//!
//! 変換し直す文字は、確定するまで本文に残し、見せるときだけ変換中の文字で隠す。やめれば、本文は触らないまま。

use std::ops::Range;

use constants::input_method::{CONTEXT_CHARS, RECONVERT_CHARS};

use crate::commands::SELF_INSERT;
use crate::editor::Editor;
use crate::event::{Effect, Preedit};
use crate::model::buffer::BufferId;
use crate::model::marks::Span;
use crate::model::refusal::GONE;
use crate::model::undo::EditKind;

/// 変換し直しているもの。
#[derive(Debug)]
pub(crate) struct Rewrite {
    buffer: BufferId,
    span: Span,
    /// 元の文字。
    was: String,
    /// 変換中の文字が届いた。
    has_begun: bool,
}

/// 確定したばかりの文字。本文もカーソルもそのままの間だけ、取り消せる。
#[derive(Debug)]
pub(crate) struct Committed {
    buffer: BufferId,
    seq: u64,
    cursor: usize,
    text: String,
}

impl Editor {
    /// 変換中の文字が変わった。
    pub(super) fn show_preedit(&mut self, preedit: Preedit) {
        let is_over = preedit.text.is_empty();
        self.keyboard.preedit = preedit;
        if !is_over {
            self.keyboard.committed = None;
        }
        let Some(mut rewrite) = self.keyboard.rewrite.take() else { return };
        let begins = !std::mem::replace(&mut rewrite.has_begun, true);
        let (id, at) = (rewrite.buffer, rewrite.span.range());
        // 問いや検索が開いていれば、変換中の文字はそちらのもの。本文の変換は、やめたことになる
        let goes_on = !is_over && self.mode.is_edit();
        if goes_on {
            self.keyboard.rewrite = Some(rewrite);
        }
        // `doc` は、問いが開いていると、その入力欄になる
        let Some(mut doc) = self.doc_of(self.windows.focus()).filter(|doc| doc.view.buffer == id) else {
            return;
        };
        if goes_on && begins {
            // 変換中の文字は、カーソルの所に見せる
            doc.clear_mark();
            doc.set_cursor(at.start);
        } else if !goes_on && !begins && doc.cursor() == at.start {
            doc.set_cursor(at.end);
        }
    }

    /// 変換中の文字で隠し、確定したら入れ替える所。見えているものと入れ替わるものが、食い違わないようにここで決める。
    ///
    /// 裏の編集やほかのコマンドで、元の文字が変わったり、カーソルが離れたりしていれば `None`。
    pub(crate) fn rewritten(&self, rewrite: &Rewrite) -> Option<Range<usize>> {
        let range = rewrite.span.range();
        let is_there = self.mode.is_edit()
            && self.view().buffer == rewrite.buffer
            && (!rewrite.has_begun || self.view().cursor == range.start)
            && self.buffer().text().slice(range.clone()) == rewrite.was;
        is_there.then_some(range)
    }

    /// 変換し直した文字を、元の文字と入れ替える。元の文字が、もう無ければ偽。
    pub(super) fn write_over(&mut self, rewrite: &Rewrite, s: &str) -> bool {
        let Some(range) = self.rewritten(rewrite) else { return false };
        let mut doc = self.doc();
        doc.break_undo();
        if s == rewrite.was {
            doc.set_cursor(range.end);
        } else {
            let end = range.start + s.len();
            doc.replace_to(range, s, EditKind::Paste, end);
        }
        doc.break_undo();
        self.keyboard.last_command = Some(&SELF_INSERT);
        true
    }

    pub(super) fn note_commit(&mut self, s: &str) {
        // 変換中の文字は 1 行の中に出すので、改行のあるものは戻せない
        let is_text = self.mode.is_edit() && !s.contains('\n');
        let (view, buffer) = (self.view(), self.buffer());
        let (id, seq, cursor) = (view.buffer, buffer.log().seq(), view.cursor);
        self.keyboard.committed = is_text.then(|| Committed { buffer: id, seq, cursor, text: s.to_owned() });
    }

    /// 選択範囲を変換し直す。
    pub(crate) fn reconvert(&mut self) -> Result<(), String> {
        let doc = self.doc();
        let range = doc.selection().ok_or("Select the text to convert again")?;
        if range.start < doc.buffer.protected_end() {
            return Err(crate::model::refusal::PROTECTED.into());
        }
        let text = doc.text().slice(range.clone()).into_owned();
        if text.chars().any(char::is_control) {
            return Err("Only text within a line, without tabs, can be converted again".into());
        }
        if text.chars().count() > RECONVERT_CHARS {
            return Err(format!("Only {RECONVERT_CHARS} characters can be converted again"));
        }
        self.start_rewrite(range, &text)?;
        self.effects.push(Effect::Reconvert(text));
        Ok(())
    }

    /// 確定したばかりの文字を、変換中に戻す。戻せるものが無ければ偽。
    pub(crate) fn undo_commit(&mut self) -> Result<bool, String> {
        let Some(last) = self.keyboard.committed.take() else { return Ok(false) };
        let (view, buffer) = (self.view(), self.buffer());
        let is_now = (view.buffer, buffer.log().seq(), view.cursor) == (last.buffer, last.seq, last.cursor);
        let start = last.cursor.saturating_sub(last.text.len());
        let is_free = start >= buffer.protected_end();
        if !self.mode.is_edit() || !is_now || !is_free || buffer.text().slice(start..last.cursor) != last.text
        {
            return Ok(false);
        }
        self.start_rewrite(start..last.cursor, &last.text)?;
        self.effects.push(Effect::UndoCommit(last.text));
        Ok(true)
    }

    fn start_rewrite(&mut self, range: Range<usize>, was: &str) -> Result<(), String> {
        let id = self.view().buffer;
        let span = self.buffers.get_mut(id).ok_or(GONE)?.span(range);
        self.keyboard.rewrite = Some(Rewrite { buffer: id, span, was: was.to_owned(), has_begun: false });
        Ok(())
    }

    /// 本文で打ち始めるときの、カーソルより前の文字。変換の手がかりになる。
    pub fn conversion_context(&self) -> Option<String> {
        if !self.mode.is_edit() || !self.settings().input_context {
            return None;
        }
        let (text, cursor) = (self.buffer().text(), self.view().cursor);
        let line = text.line_start(text.line_of(cursor));
        let most = CONTEXT_CHARS * char::MAX.len_utf8();
        let near = text.slice(text.ceil(line.max(cursor.saturating_sub(most)))..cursor);
        let near = near.rsplit(char::is_control).next().unwrap_or_default();
        let skipped = near.chars().count().saturating_sub(CONTEXT_CHARS);
        let near: String = near.chars().skip(skipped).collect();
        (!near.is_empty()).then_some(near)
    }
}
