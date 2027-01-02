//! Git の変更を、左右に並べて比べる。
//!
//! 記録してある側は git に尋ね、写しにして見せる。まだ記録していない側は、ファイルそのものなので書き換えられる。

use std::path::PathBuf;

use constants::git::SHORT_ID_CHARS;
use git::{Change, Operation};

use super::Origin;
use super::head::Tour;
use crate::command::CommandResult;
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Reply, Request};
use crate::outside::jobs::Answer;
use crate::window::layout::WindowId;

/// 変わったファイル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::commands) struct ChangedFile {
    pub root: PathBuf,
    /// 無ければ、まだ記録していない変更。
    pub commit: Option<String>,
    /// `root` からの、`/` 区切りのもの。
    pub path: String,
    pub change: Change,
    /// 名前を変える前のもの。
    pub from: Option<String>,
}

impl ChangedFile {
    /// 変わる前の、コミットとその中のパス。足したものには無い。
    fn before(&self) -> Option<(String, String)> {
        let revision = self.commit.as_ref().map_or("HEAD".to_owned(), |commit| format!("{commit}^"));
        (!self.change.is_new()).then(|| (revision, self.from.clone().unwrap_or_else(|| self.path.clone())))
    }

    /// 比べた後に変わりうる、記録してある側の読み方。コミットの中身は変わらない。
    ///
    /// 比べている間に記録したかもしれないので、今の名前で尋ね、無ければ、比べ始めたときの名前で尋ねる。
    pub(super) fn committed(&self) -> Option<(Operation, Option<Operation>)> {
        if self.commit.is_some() {
            return None;
        }
        let now = Operation::Show { revision: "HEAD".into(), path: self.path.clone() };
        let old = self.before().map(|(revision, path)| Operation::Show { revision, path });
        Some((now, old))
    }
}

/// 比べる片側。
#[derive(Debug)]
enum Half {
    /// 作業ツリーのファイル。
    Working,
    Asked(Request, String),
    Ready(String, String),
}

/// git の答えを待っている比較。
#[derive(Debug)]
pub(super) struct Waiting {
    file: ChangedFile,
    /// 続けて見ていく並び。あれば、頼んだサイドバーを残す。
    tour: Option<Tour>,
    /// 比べている所から、次か前へ動いている向き。選んだものなら `None`。
    step: Option<i64>,
    /// 頼んだときに選んでいたペイン。そこを離れたら、もう要らない。
    from: WindowId,
    halves: [Half; 2],
}

impl Editor {
    /// 変わったファイルの前と後を比べる。
    pub(in crate::commands) fn compare_change(&mut self, file: ChangedFile) {
        self.compare_of(file, None, None);
    }

    pub(super) fn compare_of(&mut self, file: ChangedFile, tour: Option<Tour>, step: Option<i64>) {
        let (old, after) = (file.before(), file.commit.clone());
        let is_gone = file.change == Change::Deleted;
        let halves = [
            self.ask_half(&file, old),
            match after {
                None if !is_gone => Half::Working,
                after => {
                    let new = after.filter(|_| !is_gone).map(|commit| (commit, file.path.clone()));
                    self.ask_half(&file, new)
                }
            },
        ];
        let from = self.windows.focus();
        self.drop_waiting();
        self.features.diff.waiting = Some(Waiting { file, tour, step, from, halves });
        self.open_change();
    }

    /// 頼んだものを待つのをやめる。
    pub(super) fn drop_waiting(&mut self) -> Option<Waiting> {
        if let Some(seeking) = self.features.diff.seeking.take() {
            self.cancel(seeking.request());
        }
        let waiting = self.features.diff.waiting.take()?;
        for half in &waiting.halves {
            if let Half::Asked(request, _) = half {
                self.cancel(*request);
            }
        }
        Some(waiting)
    }

    /// 記録してある片側を尋ねる。無い側は、空の本文にする。
    fn ask_half(&mut self, file: &ChangedFile, at: Option<(String, String)>) -> Half {
        let label = |path: &str, of: &str| format!("{} <{of}>", paths::name_of(path.as_ref()));
        let Some((revision, path)) = at else {
            return Half::Ready(label(&file.path, "none"), String::new());
        };
        let (id, parent) = revision.split_at(revision.find('^').unwrap_or(revision.len()));
        let name = label(&path, &format!("{}{parent}", id.get(..SHORT_ID_CHARS).unwrap_or(id)));
        let operation = Operation::Show { revision, path };
        let request = self.start_git(&file.root, operation, |e, answer, _| e.half_shown(answer));
        self.waits_for_conversion(request);
        Half::Asked(request, name)
    }

    fn half_shown(&mut self, answer: Answer) {
        let Some(waiting) = &mut self.features.diff.waiting else { return };
        let is_asked = |h: &&mut Half| matches!(h, Half::Asked(request, _) if *request == answer.request);
        let Some(half) = waiting.halves.iter_mut().find(is_asked) else { return };
        match (std::mem::replace(half, Half::Working), answer.reply) {
            (Half::Asked(_, name), Reply::Git(Ok(text))) => {
                *half = Half::Ready(name, text);
                self.open_change();
            }
            (_, Reply::Git(Err(reason))) => {
                let Some(Waiting { file, tour, step, from, .. }) = self.drop_waiting() else { return };
                if !self.stays_at(from) {
                    return;
                }
                // 子の保管庫のように、本文の無いものもある
                match (tour, step) {
                    (Some(tour), step) => self.skip_change(tour, step, from, &reason),
                    (None, Some(direction)) => {
                        self.note_skipped(file.path.as_ref(), &reason);
                        self.step_change(&file, direction)
                            .unwrap_or_else(|reason| self.echo_skipped(&reason));
                    }
                    (None, None) => self.ask_unified(&file, false),
                }
            }
            _ => _ = self.drop_waiting(),
        }
    }

    /// 両側がそろっていれば見せる。
    fn open_change(&mut self) {
        let is_ready = |w: &mut Waiting| !w.halves.iter().any(|h| matches!(h, Half::Asked(..)));
        let Some(Waiting { file, tour, from, halves, .. }) = self.features.diff.waiting.take_if(is_ready)
        else {
            return;
        };
        if !self.stays_at(from) {
            return;
        }
        let path = paths::clean(&file.root.join(&file.path));
        let mut guests = Vec::new();
        let buffers = halves.map(|half| match half {
            Half::Ready(name, text) => {
                let id = self.add_copy(&name, &path, text);
                guests.push(id);
                id
            }
            Half::Working | Half::Asked(..) => self.side_of(&path, &mut guests),
        });
        if tour.is_some() {
            self.rest_panel();
        } else {
            self.leave_panel(true);
        }
        if let Err(reason) = self.compare_sides(buffers, guests, Some(Origin::Change(file, tour))) {
            self.echo(reason);
        }
    }

    /// 同じ変更の、次か前のファイル。
    pub(super) fn step_change(&mut self, file: &ChangedFile, direction: i64) -> CommandResult {
        let files = self.changed_files(&file.root, file.commit.as_deref());
        let here =
            files.iter().position(|f| f.path == file.path).ok_or("The changes are no longer listed")?;
        let next = here.checked_add_signed(direction as isize).and_then(|at| files.get(at));
        let end = if direction > 0 { "No more changed files" } else { "No previous changed files" };
        let next = next.ok_or(end)?.clone();
        self.compare_of(next, None, Some(direction));
        Ok(())
    }
}
