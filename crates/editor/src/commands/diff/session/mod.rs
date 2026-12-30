//! 比べている間のこと。編集に合わせて比べ直し、左右を並べて送り、違いを写す。

use std::path::{Path, PathBuf};

use compare::{Comparison, Hunk, Kind, Options, Side as Changes, replacement};
use constants::compare::MAX_BYTES;
use style::Face;

use super::{EDIT_LAYER, LAYER, MOVED_ON, NOT_HERE, Origin};
use crate::command::CommandResult;
use crate::commands::READ_ONLY;
use crate::display::Rows;
use crate::display::blocks::{BlockRow, Side};
use crate::editor::{Block, Editor};
use crate::event::{Reply, Request, Task};
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId};
use crate::model::doc::{Doc, Point};
use crate::model::line_marks::{LineMark, LineMarks};
use crate::model::undo::{EditKind, Version};
use crate::model::view::{Anchor, View};
use crate::outside::files::Saves;
use crate::outside::host::Host;
use crate::outside::jobs::Answer;
use crate::outside::paths;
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
        guests: Vec<BufferId>,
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
        self.features.diff.session = Some(Session {
            windows: [left, right],
            buffers,
            options: self.features.diff.options,
            before,
            guests,
            origin,
            found: None,
            running: None,
            copied: None,
            tops: None,
            cursors: None,
            is_new: true,
            is_editing: false,
        });
        self.close_guests(&old);
        Ok(())
    }

    /// 印を外し、比べるのをやめる。ペインとバッファには触らない。
    fn end_diff(&mut self) -> Option<Session> {
        let session = self.features.diff.session.take()?;
        if let Some((request, _)) = session.running {
            self.cancel(request);
        }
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
        let session = self.end_diff().ok_or(NOT_HERE)?;
        self.restore_windows(session.before);
        self.close_guests(&session.guests);
        Ok(())
    }

    /// ディスクの上の内容を読み、バッファと比べる。
    pub(super) fn load_beside(&mut self, id: BufferId, path: PathBuf) {
        self.load(id, path, |e, answer, _| {
            let (Some(id), Reply::Loaded(result)) = (answer.owner, answer.reply) else { return };
            if !e.is_still_at(id) {
                return e.echo(MOVED_ON);
            }
            let Some(path) = e.buffers.get(id).and_then(|b| b.path.clone()) else { return };
            let done = result.map_err(|_| format!("Cannot read {}", path.display())).and_then(|loaded| {
                let name = format!("{} <disk>", paths::name_of(&path));
                let disk = e.add_copy(&name, &path, loaded.content);
                e.compare_sides([disk, id], vec![disk], None)
            });
            done.unwrap_or_else(|reason| e.echo(reason));
        });
    }

    /// 比べるためだけの、書き換えられない写し。`path` は言葉を決めるのに使う。
    pub(in crate::commands) fn add_copy(&mut self, name: &str, path: &Path, content: String) -> BufferId {
        let name = self.buffers.unique_name(name, None);
        self.buffers.add(Buffer::snapshot(name, path, content, self.env.line_ending))
    }

    // --- 比べ直し ---

    /// 本文が変わっていれば比べ直す。ほかのものを見せていれば、比べるのをやめる。
    pub(crate) fn keep_diff(&mut self) {
        let Some(session) = &self.features.diff.session else { return };
        let shows = |(w, id): (&WindowId, &BufferId)| self.windows.view(*w).is_some_and(|v| v.buffer == *id);
        if !session.windows.iter().zip(&session.buffers).all(shows) {
            // 候補を試しに見せているだけかもしれない
            if self.mode.prompt().is_none()
                && let Some(session) = self.end_diff()
            {
                self.close_guests(&session.guests);
            }
            return;
        }
        let [old, new] = session.buffers.map(|id| &self.buffers[id]);
        if session.running.is_some() || old.is_unread || new.is_unread {
            return;
        }
        let seqs = [old.log().seq(), new.log().seq()];
        // 前の画面に戻すと、印の無いビューになる
        let is_marked = |w: &WindowId| self.windows.view(*w).is_some_and(|v| v.line_marks.is_some());
        let is_shown = session.windows.iter().all(is_marked);
        if is_shown && session.found.as_ref().is_some_and(|found| found.seqs == seqs) {
            return;
        }
        if old.text().len().max(new.text().len()) > MAX_BYTES {
            self.end_diff();
            return self.echo("Too large to compare");
        }
        let task =
            Task::Compare { old: old.text().clone(), new: new.text().clone(), options: session.options };
        let request = self.start(task, None, |e, answer, _| e.compared(answer));
        self.features.diff.session.iter_mut().for_each(|s| s.running = Some((request, seqs)));
    }

    fn compared(&mut self, answer: Answer) {
        let Some(session) = &mut self.features.diff.session else { return };
        let Some((_, seqs)) = session.running.take_if(|(request, _)| *request == answer.request) else {
            return;
        };
        let Reply::Compared(Some(Comparison { hunks, sides })) = answer.reply else { return };
        let (windows, buffers) = (session.windows, session.buffers);
        // 比べている間に変わったのなら、`keep_diff` がもう一度頼む
        if buffers.map(|id| self.buffers[id].log().seq()) != seqs {
            return;
        }
        let is_new = std::mem::take(&mut session.is_new);
        let count = hunks.len();
        session.found = Some(Found { seqs, hunks, chosen: None });
        // 段の番号が変わった。カーソルは、行を移っていた側にだけ合わせる
        session.tops = None;
        for ((window, id), side) in windows.into_iter().zip(buffers).zip(sides) {
            // 尋ねている間に、ほかのものを見せていることがある
            if self.windows.view_of(window, id).is_none() {
                continue;
            }
            self.set_blocks(window, OWNER, fillers(&side, &self.buffers[id]));
            let marks = marks(&side, &self.buffers[id]);
            self.windows
                .view_of(window, id)
                .into_iter()
                .for_each(|view| view.line_marks = Some(marks.clone()));
        }
        if is_new {
            let from_folders = self.features.diff.session.as_ref().is_some_and(|s| s.origin.is_some());
            let keys = if from_folders {
                "n / p to move, N / P for the next file, q to go back"
            } else {
                "n / p to move, RET to edit, q to quit"
            };
            if count > 0 {
                self.go_to_difference(0);
            }
            self.echo(format!("{} ({keys})", counted(count)));
        }
    }

    pub(super) fn compare_again(&mut self) -> CommandResult {
        self.side_here()?;
        self.touched();
        self.features.diff.session.iter_mut().for_each(|s| s.found = None);
        Ok(())
    }

    pub(super) fn change_options(
        &mut self,
        change: impl FnOnce(&mut Options) -> bool,
    ) -> Result<bool, String> {
        self.side_here()?;
        let diff = &mut self.features.diff;
        let is_on = change(&mut diff.options);
        if let Some(session) = &mut diff.session {
            session.options = diff.options;
            // 走っているものは、前の決め方で比べている
            let running = session.running.take();
            session.found = None;
            running.into_iter().for_each(|(request, _)| self.cancel(request));
        }
        Ok(is_on)
    }

    // --- どこにいるか ---

    /// 選んでいるペインが、比べているどちら側か。
    fn side_here(&self) -> Result<usize, String> {
        let focus = self.windows.focus();
        let session = self.features.diff.session.as_ref();
        session.and_then(|s| s.windows.iter().position(|w| *w == focus)).ok_or(NOT_HERE.into())
    }

    /// 比べているペインを選んでいれば、そこで効くキー。
    pub(crate) fn diff_layer(&self) -> Option<Layer> {
        let session = self.features.diff.session.as_ref().filter(|_| self.mode.is_edit())?;
        self.side_here().ok()?;
        Some(if session.is_editing { EDIT_LAYER } else { LAYER })
    }

    /// 文字のキーで動く所なので、打っても本文に入れない。
    pub(crate) fn refuses_text(&self) -> bool {
        self.diff_layer() == Some(LAYER)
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

    // --- 動く ---

    pub(super) fn step_difference(&mut self, steps: i64) -> CommandResult {
        let side = self.side_here()?;
        let here = self.difference_here(side);
        let session = self.features.diff.session.as_ref().ok_or(NOT_HERE)?;
        let found = session.found.as_ref().ok_or("Still comparing")?;
        let line = self.line_in(session, side).ok_or(NOT_HERE)?;
        // 違いの無い行からは、次のものが 1 つ目
        let next = found.hunks.partition_point(|h| lines_of(h, side).start <= line) as i64;
        let to = match here {
            Some(here) => here as i64 + steps,
            None if steps > 0 => next + steps - 1,
            None => next + steps,
        };
        if found.hunks.is_empty() {
            return Err("No differences".into());
        }
        let index = usize::try_from(to).ok().filter(|to| *to < found.hunks.len());
        let index = index.ok_or(if steps > 0 { "No more differences" } else { "No previous differences" })?;
        self.go_to_difference(index);
        Ok(())
    }

    /// 左右とも、その違いへ動かす。
    fn go_to_difference(&mut self, index: usize) {
        let Some(session) = &mut self.features.diff.session else { return };
        let Some(hunk) = session.found.as_ref().and_then(|f| f.hunks.get(index)).cloned() else { return };
        let (windows, buffers) = (session.windows, session.buffers);
        let focus = windows.iter().position(|w| *w == self.windows.focus()).unwrap_or(1);
        let mut at = [0; 2];
        for (side, (window, id)) in windows.into_iter().zip(buffers).enumerate() {
            let text = self.buffers[id].text();
            let line = lines_of(&hunk, side).start.min(text.line_count() - 1);
            at[side] = line;
            if let Some(view) = self.windows.view_of(window, id) {
                view.cursor = text.line_start(line);
                (view.goal, view.selecting) = (None, None);
            }
        }
        session.found.iter_mut().for_each(|found| found.chosen = Some((index, at)));
        (session.tops, session.cursors) = (None, Some(at));
        self.display.shown_lines = Some((windows[focus], lines_of(&hunk, focus)));
    }

    /// 送った側に、もう片側を合わせる。空けた段があるので、左右の段の番号は同じになる。
    ///
    /// 比べ直しを待つ間は、空けた段が前の本文のものなので、上端だけを合わせる。カーソルは、返事が来てから合わせる。
    pub(crate) fn align_sides(&mut self, host: &mut dyn Host) {
        let Some(session) = self.features.diff.session.as_ref().filter(|s| s.found.is_some()) else { return };
        let windows = session.windows;
        let Some((tops, cursors)) = self.places(windows) else { return };
        let focus = windows.iter().position(|w| *w == self.windows.focus()).unwrap_or(1);
        let seqs = session.buffers.map(|id| self.buffers[id].log().seq());
        let is_current = session.found.as_ref().is_some_and(|found| found.seqs == seqs);
        let moves_cursor =
            |side: usize| is_current && session.cursors.is_none_or(|last| last[side] != cursors[side]);
        let moved =
            |side: &usize| moves_cursor(*side) || session.tops.is_none_or(|last| last[*side] != tops[*side]);
        let Some(leader) = [focus, 1 - focus].into_iter().find(moved) else { return };
        let moves_cursor = moves_cursor(leader);
        let place = |rows: &Rows<'_>, view: &mut View| {
            (rows.position(&view.top), rows.index_of(view.cursor), view.scroll_x)
        };
        let Some((top, cursor, scroll_x)) = self.with_rows(windows[leader], host, place) else { return };
        self.with_rows(windows[1 - leader], host, |rows, view| {
            // 高さの違うペインでは、終わりより先まで送ることになっても、そろえる方を取る
            view.top = rows.at_position(top);
            if moves_cursor {
                view.cursor = rows.line_start_at(cursor);
                (view.goal, view.selecting) = (None, None);
            }
            view.scroll_x = scroll_x;
        });
        let (tops, cursors) = self.places(windows).unzip();
        if let Some(session) = &mut self.features.diff.session {
            session.tops = tops;
            if is_current {
                session.cursors = cursors;
            }
        }
    }

    /// 左右の上端と、カーソルのある行。同じ行の中で動いただけなら、もう片側は動かさない。
    fn places(&self, windows: [WindowId; 2]) -> Option<([Top; 2], [usize; 2])> {
        let [a, b] = windows.map(|w| self.windows.view(w));
        let (a, b) = a.zip(b)?;
        let line = |view: &View| self.buffers[view.buffer].text().line_of(view.cursor);
        Some(([(a.top, a.scroll_x), (b.top, b.scroll_x)], [line(a), line(b)]))
    }

    // --- 写す ---

    /// カーソルのある違いを、`to` の側へ写す。
    pub(super) fn copy_difference(&mut self, to: usize) -> CommandResult {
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
            return Err(crate::commands::PROTECTED.into());
        }
        let version = doc.buffer.history.version();
        if let Some(session) = &mut self.features.diff.session {
            session.copied = Some((id, version));
        }
        self.echo(if to == 1 { "Copied to the right" } else { "Copied to the left" });
        Ok(())
    }

    pub(super) fn undo_copy(&mut self) -> CommandResult {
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

    pub(super) fn save_sides(&mut self) -> CommandResult {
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

fn counted(differences: usize) -> String {
    match differences {
        0 => "No differences".into(),
        1 => "1 difference".into(),
        n => format!("{n} differences"),
    }
}

/// 相手にだけある行の分の、空の段。
fn fillers(side: &Changes, buffer: &Buffer) -> Vec<Block> {
    let last = buffer.text().line_count() - 1;
    let empty = BlockRow { tint: Some(Face::Filler), ..BlockRow::default() };
    let filler = |(line, count): &(usize, usize)| Block {
        line: (*line).min(last),
        side: if *line > last { Side::Below } else { Side::Above },
        rows: vec![empty.clone(); *count],
    };
    side.gaps.iter().map(filler).collect()
}

fn marks(side: &Changes, buffer: &Buffer) -> LineMarks {
    let text = buffer.text();
    let mark = |kind| match kind {
        Kind::Added => LineMark { tint: Face::AddedLine, sign: ('+', Face::Added) },
        Kind::Removed => LineMark { tint: Face::RemovedLine, sign: ('-', Face::Removed) },
        Kind::Changed => LineMark { tint: Face::ModifiedLine, sign: ('~', Face::Modified) },
    };
    let lines = side
        .rows
        .iter()
        .map(|(lines, kind)| (text.line_start(lines.start)..text.line_start(lines.end - 1), mark(*kind)));
    let spans = side.words.iter().map(|range| (range.clone(), Face::ModifiedText));
    LineMarks::new(buffer.log().seq(), lines.collect(), spans.collect())
}
