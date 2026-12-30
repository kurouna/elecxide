//! 違いを片側へ写し、戻し、保存する。

use compare::replacement;

use super::{NOT_HERE, lines_of};
use crate::command::CommandResult;
use crate::commands::{PROTECTED, READ_ONLY};
use crate::editor::Editor;
use crate::model::doc::{Doc, Point};
use crate::model::undo::EditKind;
use crate::outside::files::Saves;

impl Editor {
    /// カーソルのある違いを、`to` の側へ写す。
    pub(in crate::commands::diff) fn copy_difference(&mut self, to: usize) -> CommandResult {
        let side = self.side_here()?;
        let index = self.difference_here(side);
        let session = self.features.diff.session.as_ref().ok_or(NOT_HERE)?;
        let texts = session.buffers.map(|id| self.buffers[id].text());
        let seqs = session.buffers.map(|id| self.buffers[id].log().seq());
        // 古い結果で写すと、違う行を書き換える
        let found = session.found.as_ref().filter(|f| f.seqs == seqs).ok_or("Still comparing")?;
        let hunk = &found.hunks[index.ok_or("No difference here; n and p move to one")?];
        let from = 1 - to;
        let edit = replacement(texts[to], lines_of(hunk, to), texts[from], lines_of(hunk, from));
        let (window, id) = (session.windows[to], session.buffers[to]);
        let (Some(buffer), Some(view)) = (self.buffers.get_mut(id), self.windows.view_mut(window)) else {
            return Err(NOT_HERE.into());
        };
        if buffer.read_only {
            return Err(READ_ONLY.into());
        }
        let mut doc = Doc { buffer, view };
        doc.break_undo();
        doc.edit(&[edit], EditKind::Paste, Point::Before);
        doc.break_undo();
        if doc.buffer.take_refusal() {
            return Err(PROTECTED.into());
        }
        let version = doc.buffer.history.version();
        if let Some(session) = &mut self.features.diff.session {
            session.copied = Some((id, version));
        }
        self.echo(if to == 1 { "Copied to the right" } else { "Copied to the left" });
        Ok(())
    }

    pub(in crate::commands::diff) fn undo_copy(&mut self) -> CommandResult {
        self.side_here()?;
        let session = self.features.diff.session.as_ref().ok_or(NOT_HERE)?;
        let (id, version) = session.copied.ok_or("Nothing was copied")?;
        let side = session.buffers.iter().position(|b| *b == id).ok_or(NOT_HERE)?;
        let window = session.windows[side];
        let (Some(buffer), Some(view)) = (self.buffers.get_mut(id), self.windows.view_mut(window)) else {
            return Err(NOT_HERE.into());
        };
        if buffer.read_only {
            return Err(READ_ONLY.into());
        }
        // 写した後の編集まで戻さない
        if buffer.history.version() != version {
            return Err("The text was edited after the copy; use undo there".into());
        }
        Doc { buffer, view }.undo();
        self.features.diff.session.iter_mut().for_each(|s| s.copied = None);
        self.echo("Undid the copy");
        Ok(())
    }

    pub(in crate::commands::diff) fn save_sides(&mut self) -> CommandResult {
        self.side_here()?;
        let session = self.features.diff.session.as_ref().ok_or(NOT_HERE)?;
        let modified = session.buffers.into_iter().filter(|id| self.buffers[*id].is_modified());
        let modified: Vec<_> = modified.collect();
        if modified.is_empty() {
            self.echo("(No changes need to be saved)");
        }
        for id in modified {
            let name = &self.buffers[id].name;
            let path =
                self.destination(id).ok_or(format!("{name} has no file; save it with C-x C-w first"))?;
            self.save(id, path, Saves::Asked)?;
        }
        Ok(())
    }
}
