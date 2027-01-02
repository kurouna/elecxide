//! 比べている間の状態。始めて終える所と、どこにいるか。

mod copy;
mod moves;
mod refresh;

use std::path::{Path, PathBuf};

use compare::{Hunk, Options};

use super::{EDIT_LAYER, LAYER, MOVED_ON, NOT_HERE, Origin};
use git::Operation;

use crate::command::CommandResult;
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Reply, Request};
use crate::model::buffer::{Buffer, BufferId};
use crate::model::language::Language;
use crate::model::layer::Layer;
use crate::model::refusal::READ_ONLY;
use crate::model::undo::Version;
use crate::model::view::Anchor;
use crate::window::layout::{Axis, WindowId};
use crate::window::windows::Configuration;

const OWNER: &str = "diff";

#[derive(Debug)]
pub(super) struct Session {
    windows: [WindowId; 2],
    buffers: [BufferId; 2],
    options: Options,
    /// 比べ始める前の画面。
    pub before: Configuration,
    /// 比べるために開いたバッファ。終えたら閉じる。
    guests: Vec<BufferId>,
    pub origin: Option<Origin>,
    /// ディスクの上の内容の写し。比べ直すときに読み直す。
    disk: Option<BufferId>,
    /// 記録してある側の、尋ね直している新しい内容と、それが無かったときに次に尋ねるもの。
    committed: Option<(Request, Option<Operation>)>,
    found: Option<Found>,
    running: Option<(Request, [u64; 2])>,
    /// 最後に写した先と、その直後の版。
    copied: Option<(BufferId, Version)>,
    /// 最後にそろえたときの、左右の上端とカーソル。無ければ、そろえ直す。
    tops: Option<[Top; 2]>,
    /// カーソルのある行。
    cursors: Option<[usize; 2]>,
    /// まだ 1 度も結果を見せていない。
    is_new: bool,
    is_editing: bool,
}

/// ペインの上端と、横に送った量。
type Top = (Anchor, f32);

/// 比べた結果と、比べた本文の版。
#[derive(Debug)]
struct Found {
    seqs: [u64; 2],
    hunks: Vec<Hunk>,
    /// 選んでいる違いと、選んだときの左右のカーソルの行。カーソルが動いていれば、カーソルの所のものを使う。
    /// 番号は `hunks` のものなので、比べ直せば一緒に捨てる。
    chosen: Option<(usize, [usize; 2])>,
}

/// 違いの、片側の行。
fn lines_of(hunk: &Hunk, side: usize) -> std::ops::Range<usize> {
    [&hunk.old, &hunk.new][side].clone()
}

impl Editor {
    // --- 始めと終わり ---

    /// 左右に並べて比べる。`guests` は、終えたら閉じるバッファ。
    pub(super) fn compare_sides(
        &mut self,
        buffers: [BufferId; 2],
        mut guests: Vec<BufferId>,
        origin: Option<Origin>,
    ) -> CommandResult {
        if buffers[0] == buffers[1] {
            self.close_guests(&guests);
            return Err("Both sides are the same buffer".into());
        }
        let last = self.end_diff();
        self.windows.focus_target();
        self.remember_point();
        // 続けて比べるときは、最初に比べる前の画面まで戻れるようにする
        let (before, old) = match last {
            Some(last) => (last.before, last.guests),
            None => (self.windows.configuration(), Vec::new()),
        };
        self.windows.delete_others();
        let left = self.windows.target();
        let right = self.windows.split(Axis::Row);
        for (window, id) in [left, right].into_iter().zip(buffers) {
            if let Some(buffer) = self.buffers.get(id) {
                self.windows.show(window, id, buffer);
            }
        }
        self.windows.select(right);
        self.windows.record(before.clone());
        // 前の比べ物で開き、今度も使うものは、今度の終わりに閉じる
        let (kept, unused): (Vec<_>, Vec<_>) = old.into_iter().partition(|id| buffers.contains(id));
        guests.extend(kept);
        self.features.diff.session = Some(Session {
            windows: [left, right],
            buffers,
            options: self.features.diff.options,
            before,
            guests,
            origin,
            disk: None,
            committed: None,
            found: None,
            running: None,
            copied: None,
            tops: None,
            cursors: None,
            is_new: true,
            is_editing: false,
        });
        self.close_guests(&unused);
        Ok(())
    }

    /// 印を外し、比べるのをやめる。ペインとバッファには触らない。
    fn end_diff(&mut self) -> Option<Session> {
        // 比べるものが替わるか、終わる。前の所から頼んだものは、もう要らない
        self.drop_waiting();
        let mut session = self.features.diff.session.take()?;
        let running = session.running.map(|(request, _)| request);
        let committed = session.committed.take().map(|(request, _)| request);
        running.into_iter().chain(committed).for_each(|request| self.cancel(request));
        for (window, buffer) in session.windows.into_iter().zip(session.buffers) {
            if let Some(view) = self.windows.view_of(window, buffer) {
                view.line_marks = None;
                view.added.replace(OWNER, []);
            }
        }
        Some(session)
    }

    /// 消えるバッファを比べていれば、やめる。残すと、無いバッファを見に行く。
    pub(crate) fn leave_diff_of(&mut self, id: BufferId) -> Vec<BufferId> {
        let is_side = self.features.diff.session.as_ref().is_some_and(|s| s.buffers.contains(&id));
        let session = if is_side { self.end_diff() } else { None };
        session.map_or_else(Vec::new, |session| session.guests)
    }

    /// 書き換えておらず、どこにも出ていないものだけを閉じる。
    pub(crate) fn close_guests(&mut self, guests: &[BufferId]) {
        for &id in guests {
            let is_shown =
                self.windows.ids().into_iter().any(|w| self.windows.view(w).is_some_and(|v| v.buffer == id));
            if !is_shown && self.buffers.get(id).is_some_and(|b| !b.is_modified()) {
                self.remove_buffer(id);
            }
        }
    }

    pub(super) fn quit_diff(&mut self) -> CommandResult {
        self.features.diff.skipped.clear();
        let session = self.end_diff().ok_or(NOT_HERE)?;
        self.restore_windows(session.before);
        self.close_guests(&session.guests);
        Ok(())
    }

    /// ディスクの上の内容を読み、バッファと比べる。
    pub(super) fn load_beside(&mut self, id: BufferId, path: PathBuf) {
        let request = self.load(id, path, |e, answer, _| {
            let (Some(id), Reply::Loaded(result)) = (answer.owner, answer.reply) else { return };
            if !e.is_still_at(id) {
                return e.echo(MOVED_ON);
            }
            let Some(path) = e.buffers.get(id).and_then(|b| b.path.clone()) else { return };
            let done = result.map_err(|_| format!("Cannot read {}", path.display())).and_then(|loaded| {
                let name = format!("{} <disk>", paths::name_of(&path));
                let disk = e.add_copy(&name, &path, loaded.content);
                e.compare_sides([disk, id], vec![disk], None)?;
                e.features.diff.session.iter_mut().for_each(|s| s.disk = Some(disk));
                Ok(())
            });
            done.unwrap_or_else(|reason| e.echo(reason));
        });
        if let Some(request) = request {
            self.waits_for_conversion(request);
        }
    }

    /// 比べるためだけの、書き換えられない写し。`path` は言葉を決めるのに使う。
    pub(in crate::commands) fn add_copy(&mut self, name: &str, path: &Path, content: String) -> BufferId {
        let name = self.buffers.unique_name(name, None);
        // 開いていれば、使う人が選んだ言語かもしれない
        let open = self.buffer_visiting(path).and_then(|id| self.buffers.get(id));
        let language = open.map_or_else(|| Language::of_path(path), |buffer| buffer.language);
        self.buffers.add(Buffer::snapshot(name, path, language, content, self.env.line_ending))
    }

    // --- どこにいるか ---

    /// 頼んだ所にまだいるか。比べている 2 つのペインは、1 つの所とみなす。
    pub(in crate::commands::diff) fn stays_at(&self, from: WindowId) -> bool {
        let (now, session) = (self.windows.focus(), self.features.diff.session.as_ref());
        let is_there =
            now == from || session.is_some_and(|s| [now, from].iter().all(|w| s.windows.contains(w)));
        is_there && self.mode.prompt().is_none()
    }

    /// 選んでいるペインが、比べているどちら側か。
    fn side_here(&self) -> Result<usize, String> {
        let focus = self.windows.focus();
        let session = self.features.diff.session.as_ref();
        session.and_then(|s| s.windows.iter().position(|w| *w == focus)).ok_or(NOT_HERE.into())
    }

    /// 比べているペインを選んでいれば、そこで効くキー。
    pub(crate) fn diff_layer(&self) -> Option<Layer> {
        let session = self.features.diff.session.as_ref()?;
        self.side_here().ok()?;
        Some(if session.is_editing { EDIT_LAYER } else { LAYER })
    }

    /// 文字のキーで動く所なので、打っても本文に入れない。
    pub(crate) fn refuses_text(&self) -> bool {
        self.mode.is_edit() && self.diff_layer() == Some(LAYER)
    }

    pub(super) fn set_editing(&mut self, is_editing: bool) -> CommandResult {
        self.side_here()?;
        if is_editing && self.buffer().read_only {
            return Err(READ_ONLY.into());
        }
        self.features.diff.session.iter_mut().for_each(|s| s.is_editing = is_editing);
        self.echo(if is_editing { "Editing; C-c C-c to use the comparison keys again" } else { "Comparing" });
        Ok(())
    }

    /// カーソルのある違い。
    fn difference_here(&self, side: usize) -> Option<usize> {
        let session = self.features.diff.session.as_ref()?;
        let line = self.line_in(session, side)?;
        let found = session.found.as_ref()?;
        if let Some((index, _)) = found.chosen.filter(|(_, at)| at[side] == line) {
            return Some(index);
        }
        // 終わりに足された分は、最後の行で選ぶ
        let last = self.buffers[session.buffers[side]].text().line_count() - 1;
        found.hunks.iter().position(|h| {
            let lines = lines_of(h, side);
            lines.contains(&line) || lines.is_empty() && lines.start.min(last) == line
        })
    }

    fn line_in(&self, session: &Session, side: usize) -> Option<usize> {
        let view = self.windows.view(session.windows[side])?;
        Some(self.buffers[view.buffer].text().line_of(view.cursor))
    }

    /// モードラインに出す、違いの数と何番目か。
    pub(crate) fn diff_label(&self, window: WindowId) -> Option<String> {
        let session = self.features.diff.session.as_ref()?;
        let side = session.windows.iter().position(|w| *w == window)?;
        let Some(found) = &session.found else { return Some("Diff …".into()) };
        let edit = if session.is_editing { " edit" } else { "" };
        Some(match self.difference_here(side) {
            Some(index) => format!("Diff {}/{}{edit}", index + 1, found.hunks.len()),
            None => format!("Diff {}{edit}", found.hunks.len()),
        })
    }
}
