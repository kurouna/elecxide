//! 外からの操作の受け口。プラグインと AI エージェントのためのもので、使う人の打鍵の途中には割り込まない。

use std::ops::Range;

use crate::command::CommandResult;
use crate::editor::Editor;
use crate::event::{Outcome, Request};
use crate::model::buffer::BufferId;
use crate::model::doc::{Doc, Point};
use crate::model::undo::EditKind;
use crate::model::view::View;
use crate::outside::host::Host;

/// ある版の本文に対する編集。範囲は重ならないこと。
#[derive(Clone, Debug)]
pub struct Edits {
    /// `Effect::Edited` に付けて返す、好きな番号。
    pub request: Request,
    pub buffer: BufferId,
    pub seq: u64,
    pub edits: Vec<(Range<usize>, String)>,
}

impl Editor {
    /// 外から、名前でコマンドを実行する。最後に選んだ本文のペインで働く。
    ///
    /// 使う人の状態は借りない。問いやキー列の途中なら `Busy` を返し、足りない引数は尋ねずに失敗にする。
    /// 使う人の続けてのキルや、エコー行も変えない。
    pub fn call(&mut self, name: &str, args: Vec<String>, host: &mut dyn Host) -> Outcome {
        if self.is_engaged() {
            return Outcome::Busy;
        }
        let Some(spec) = self.catalog.get(name) else {
            return Outcome::Failed(format!("Unknown command: {name}"));
        };
        let (panel, previous) = (self.windows.focused_dock(), self.keyboard.last_command.take());
        let echo = self.notes.echo.take();
        self.windows.focus_target();
        let filled = self.checked(spec, None, args).and_then(|args| {
            let missing = |n: usize| format!("{name} needs {} arguments; got {n}", spec.args.len());
            self.fill(None, spec, None, args).map_err(|args| missing(args.len()))
        });
        let result = filled.and_then(|args| self.perform(None, spec, None, &args, host));
        let is_done = self.mode.is_edit();
        self.close_minibuffer();
        self.finish_mode();
        let said = std::mem::replace(&mut self.notes.echo, echo);
        self.keyboard.last_command = previous;
        if let Some(panel) = panel.filter(|p| self.windows.view(*p).is_some()) {
            self.windows.select(panel);
        }
        self.settle(host);
        match result {
            Err(reason) => Outcome::Failed(reason),
            Ok(()) if !is_done => Outcome::Failed(format!("{name} needs the keyboard")),
            Ok(()) if self.is_opening() || self.is_awaited() => Outcome::Working,
            Ok(()) => Outcome::Done(said),
        }
    }

    /// 使う人が、何かの途中か。
    fn is_engaged(&self) -> bool {
        let k = &self.keyboard;
        !self.mode.is_edit()
            || self.is_opening()
            || !(k.pending.is_empty() && k.steps.is_empty() && k.preedit.text.is_empty())
            || k.argument.is_some()
            || k.quoting.is_some()
    }

    /// 編集をまとめて 1 回の undo として加える。
    ///
    /// 頼んだ後に本文が変わっていても、離れた所の変更なら位置をずらして加える。
    /// 同じ所が変わっていれば、利用者の編集を壊さないよう何もしない。
    pub fn apply_edits(&mut self, edits: Edits) -> CommandResult {
        let Edits { buffer: id, seq, mut edits, .. } = edits;
        let buffer = self.buffers.get_mut(id).ok_or("The buffer is gone")?;
        if buffer.is_unread {
            return Err("The file is not read yet".into());
        }
        if buffer.read_only {
            return Err(crate::model::refusal::READ_ONLY.into());
        }
        let patches = buffer.log().since(seq).ok_or("The buffer has changed too much")?;
        for patch in patches {
            for (range, _) in &mut edits {
                *range = patch.shift_range(range).ok_or("The same text was edited meanwhile")?;
            }
        }
        edits.sort_by_key(|(r, _)| (r.start, r.end));
        if edits.windows(2).any(|w| w[0].0.end > w[1].0.start) {
            return Err("The edits overlap".into());
        }
        let text = buffer.text();
        if edits
            .iter()
            .any(|(r, _)| r.start > r.end || text.floor(r.start) != r.start || text.floor(r.end) != r.end)
        {
            return Err("An edit is outside the buffer or splits a character".into());
        }
        // 利用者のビューは借りない。見ている所も選択も、ほかのペインの編集と同じように付いて行くだけ
        let mut view = View::new(id, buffer);
        let active = self.windows.target_view();
        if active.buffer == id {
            view.cursor = active.cursor;
        }
        let mut doc = Doc { buffer, view: &mut view };
        doc.break_undo();
        doc.edit(&edits, EditKind::Paste, Point::Before);
        doc.break_undo();
        if doc.buffer.take_refusal() { Err(crate::model::refusal::PROTECTED.into()) } else { Ok(()) }
    }
}
