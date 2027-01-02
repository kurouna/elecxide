//! 編集に合わせて比べ直し、左右の空ける段と印を付け直す。

use std::path::Path;

use compare::{Comparison, Kind, Options, Side as Changes};
use constants::compare::MAX_BYTES;
use git::Operation;
use style::Face;

use super::{Found, OWNER, Session};
use crate::command::{CommandResult, counted};
use crate::commands::diff::Origin;
use crate::display::place::Block;
use crate::editor::Editor;
use crate::event::{Reply, Task};
use crate::model::buffer::{Buffer, BufferId};
use crate::model::marks::blocks::{BlockRow, Side};
use crate::model::marks::line_marks::{LineMark, LineMarks};
use crate::model::revision::Revision;
use crate::outside::jobs::Answer;
use crate::window::layout::WindowId;

const UNREADABLE: &str = "Cannot read the file again";

impl Editor {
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
        let Reply::Compared(found) = answer.reply else { return };
        let Comparison { hunks, sides } = match found {
            Ok(found) => found,
            Err(reason) => {
                // 同じものを頼み直しても、またできない
                self.end_diff();
                return self.echo(format!("Cannot compare: {reason}"));
            }
        };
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
            self.echo_skipped(&format!("{} ({keys})", number_of(count)));
        }
    }

    pub(in crate::commands::diff) fn compare_again(&mut self) -> CommandResult {
        self.side_here()?;
        self.touched();
        self.features.diff.session.iter_mut().for_each(|s| s.found = None);
        self.read_sides();
        Ok(())
    }

    /// 写しと、比べるために開いたファイルを、今の内容にする。前から開いていたものと編集したものには触らない。
    fn read_sides(&mut self) {
        let Some(session) = &self.features.diff.session else { return };
        let (disk, guests) = (session.disk, session.guests.clone());
        if let Some(Origin::Change(file, _)) = &session.origin
            && let Some((operation, next)) = file.committed()
        {
            let root = file.root.clone();
            self.ask_committed(&root, operation, next);
        }
        for id in guests.into_iter().filter(|id| Some(*id) != disk) {
            let Some(buffer) = self.buffers.get(id).filter(|b| !b.is_modified() && !b.is_unread) else {
                continue;
            };
            let Some(path) = buffer.path.clone() else { continue };
            self.read_for(id, Task::Reload { path, basis: buffer.basis() }, |e, answer, _| {
                let (Some(id), Reply::Reloaded(result)) = (answer.owner, answer.reply) else { return };
                match result {
                    Ok(loaded) if e.fits(id, &loaded) => {
                        e.replace_with(id, loaded).into_iter().for_each(|locked| e.echo(locked));
                    }
                    Ok(_) => {}
                    Err(_) => e.echo(UNREADABLE),
                }
            });
        }
        if let Some(disk) = disk {
            self.read_disk_side(disk);
        }
    }

    fn read_disk_side(&mut self, disk: BufferId) {
        let Some(Session { buffers: [old, new], .. }) = &self.features.diff.session else { return };
        let live = if *old == disk { *new } else { *old };
        let Some(path) = self.buffers[live].path.clone() else { return };
        let task = Task::Reload { path, basis: self.buffers[disk].basis() };
        self.read_for(disk, task, |e, answer, _| {
            let (Some(id), Reply::Reloaded(result)) = (answer.owner, answer.reply) else { return };
            match (result, e.buffers.get_mut(id)) {
                // 写しも、書けるようにすれば編集できる
                (Ok(loaded), Some(buffer)) if buffer.is_at(&loaded.content.basis) => {
                    e.windows.reload(id, buffer, *loaded.content, loaded.encoding);
                }
                (Err(_), _) => e.echo(UNREADABLE),
                (Ok(_), _) => {}
            }
        });
    }

    fn ask_committed(&mut self, root: &Path, operation: Operation, next: Option<Operation>) {
        let request = self.start_git(root, operation, |e, answer, _| e.committed_again(answer));
        let old = self.features.diff.session.as_mut().and_then(|s| s.committed.replace((request, next)));
        old.into_iter().for_each(|(request, _)| self.cancel(request));
    }

    /// 記録してある側は、いつも左の写し。
    fn committed_again(&mut self, answer: Answer) {
        let Some(session) = &mut self.features.diff.session else { return };
        let Some((_, next)) = session.committed.take_if(|(request, _)| *request == answer.request) else {
            return;
        };
        let id = session.buffers[0];
        let Reply::Git(found) = answer.reply else { return };
        let text = match (found, &session.origin) {
            (Ok(text), _) => text,
            (Err(reason), Some(Origin::Change(file, _))) if git::is_missing(&reason) => {
                if let Some(operation) = next {
                    let root = file.root.clone();
                    return self.ask_committed(&root, operation, None);
                }
                // まだ記録していないか、消したことを記録した
                String::new()
            }
            (Err(reason), _) => return self.echo(reason),
        };
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        let (revision, encoding) = (Revision::rough(buffer.basis(), text), buffer.encoding.clone());
        self.windows.reload(id, buffer, revision, encoding);
    }

    pub(in crate::commands::diff) fn change_options(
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
}

fn number_of(differences: usize) -> String {
    if differences == 0 { "No differences".into() } else { counted(differences, "difference") }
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
