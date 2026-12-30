//! 外からの編集の受け口。拡張 (プラグイン) も AI エージェントも、キー操作と同じ入口を通る。
//!
//! 実行のしかた (WebAssembly、MCP など) はここでは決めない。決めるのは次の 2 つだけ:
//! 足したコマンドは `Effect::Invoke` で外へ頼むことと、返ってきた編集は 1 回の undo になること。

use std::ops::Range;

use text::Text;

use crate::command::{CommandResult, CommandSpec, Traits};
use crate::editor::Editor;
use crate::event::{Effect, Request};
use crate::model::buffer::BufferId;
use crate::model::doc::{Doc, Point};
use crate::model::undo::EditKind;
use crate::model::view::View;

/// 拡張に渡す、頼んだ時点の写し。
#[derive(Clone, Debug)]
pub struct Invocation {
    pub request: Request,
    pub command: &'static str,
    pub buffer: BufferId,
    /// `text` の版。返す編集に付ける。
    pub seq: u64,
    pub text: Text,
    pub cursor: usize,
    pub selection: Option<Range<usize>>,
}

/// ある版の本文に対する編集。範囲は重ならないこと。
#[derive(Clone, Debug)]
pub struct Edits {
    pub buffer: BufferId,
    pub seq: u64,
    pub edits: Vec<(Range<usize>, String)>,
}

impl Editor {
    /// 拡張のコマンドを足す。`M-x` にもキー割り当てにも、組み込みと同じように使える。
    pub fn register_command(&mut self, name: String, doc: String) -> CommandResult {
        let spec = CommandSpec::new(String::leak(name), String::leak(doc), Traits::EDITS, |c| {
            let request = c.editor.request();
            let command = c.command;
            let mut doc = c.doc();
            let invocation = Invocation {
                request,
                command,
                buffer: doc.view.buffer,
                seq: doc.buffer.log().seq(),
                text: doc.text().clone(),
                cursor: doc.cursor(),
                selection: doc.selection(),
            };
            doc.clear_mark();
            c.editor.effects.push(Effect::Invoke(invocation));
            Ok(())
        });
        let name = spec.name;
        if self.catalog.add(spec) { Ok(()) } else { Err(format!("{name} is already defined")) }
    }

    /// 編集をまとめて 1 回の undo として加える。
    ///
    /// 頼んだ後に本文が変わっていても、離れた所の変更なら位置をずらして加える。
    /// 同じ所が変わっていれば、利用者の編集を壊さないよう何もしない。
    pub fn apply_edits(&mut self, edits: Edits) -> CommandResult {
        let Edits { buffer: id, seq, mut edits } = edits;
        let buffer = self.buffers.get_mut(id).ok_or("The buffer is gone")?;
        if buffer.read_only {
            return Err(crate::commands::READ_ONLY.into());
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
        let active = self.windows.active_view();
        if active.buffer == id {
            view.cursor = active.cursor;
        }
        let mut doc = Doc { buffer, view: &mut view };
        doc.break_undo();
        doc.edit(&edits, EditKind::Paste, Point::Before);
        doc.break_undo();
        if doc.buffer.take_refusal() { Err(crate::commands::PROTECTED.into()) } else { Ok(()) }
    }
}
