//! 外からの編集の受け口。拡張 (プラグイン) も AI エージェントも、キー操作と同じ入口を通る。
//!
//! 実行のしかた (WebAssembly、MCP など) はここでは決めない。決めるのは次の 2 つだけ:
//! 足したコマンドは `Effect::Invoke` で外へ頼むことと、返ってきた編集は 1 回の undo になること。

use std::ops::Range;

use text::{Change, Text};

use crate::buffer::BufferId;
use crate::command::{CommandResult, CommandSpec, Traits};
use crate::doc::Doc;
use crate::editor::Editor;
use crate::event::{Effect, Request};
use crate::undo::EditKind;
use crate::view::View;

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
            let doc = c.doc();
            let invocation = Invocation {
                request,
                command,
                buffer: doc.view.buffer,
                seq: doc.buffer.log().seq(),
                text: doc.text().clone(),
                cursor: doc.cursor(),
                selection: doc.selection(),
            };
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
        let buffer = self.buffers.get_mut(&id).ok_or("The buffer is gone")?;
        if buffer.read_only {
            return Err(crate::commands::READ_ONLY.into());
        }
        let changes = buffer.log().since(seq).ok_or("The buffer has changed too much")?;
        for change in changes {
            for (range, _) in &mut edits {
                *range = rebase(change, range).ok_or("The same text was edited meanwhile")?;
            }
        }
        edits.sort_by_key(|(r, _)| (r.start, r.end));
        if edits.windows(2).any(|w| w[0].0.end > w[1].0.start) {
            return Err("The edits overlap".into());
        }
        if edits.last().is_some_and(|(r, _)| r.end > buffer.text().len()) {
            return Err("An edit is outside the buffer".into());
        }
        let mut detached = View::new(id, buffer);
        let active = self.windows.active_view_mut();
        let view = if active.buffer == id { active } else { &mut detached };
        view.catch_up(buffer);
        Doc { buffer, view }.transaction(|doc| {
            for (range, with) in edits.into_iter().rev() {
                doc.replace(range, &with, EditKind::Paste);
            }
        });
        Ok(())
    }
}

/// 変更の後での範囲。変更と重なっていれば `None`。
fn rebase(change: &Change, range: &Range<usize>) -> Option<Range<usize>> {
    let old_end = change.start + change.old_len;
    if range.end <= change.start {
        Some(range.clone())
    } else if range.start >= old_end {
        Some(change.shift(range.start)..change.shift(range.end))
    } else {
        None
    }
}
