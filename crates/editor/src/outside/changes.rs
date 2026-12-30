//! 外での変更に気付き、取り込む。
//!
//! 開いているファイルのあるフォルダを見張り、何かあれば裏でファイルの様子を見る。書き換えていないバッファは
//! 読み直し、書き換えているものは印を付けるだけにする。どちらの版を残すかは、使う人が決める。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::editor::Editor;
use crate::event::{Effect, FileState, LoadedFile, OpenError, Reply, Request, Task};
use crate::model::buffer::{BufferId, FileStamp, Outside};
use crate::outside::jobs::Answer;
use crate::outside::paths;

#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// 見張るよう頼んだフォルダ。
    watched: BTreeSet<PathBuf>,
    /// 調べているファイルと、頼んだときに知っていた様子。
    checking: Option<Vec<(BufferId, FileStamp)>>,
    /// 調べている間に、また変わったかもしれない。
    again: bool,
    /// 読み直している途中。
    loading: BTreeMap<BufferId, Request>,
}

impl Editor {
    /// 見張るフォルダを、今開いているものに合わせる。
    pub(crate) fn keep_watch(&mut self) {
        let files = self.buffers.iter().filter_map(|(_, b)| b.dir());
        let repositories = self.projects.git_dirs();
        let dirs = files.chain(repositories).filter(|dir| !paths::is_network(&dir.to_string_lossy()));
        let dirs: BTreeSet<&Path> = dirs.collect();
        if !dirs.iter().copied().eq(self.changes.watched.iter().map(PathBuf::as_path)) {
            self.changes.watched = dirs.into_iter().map(Path::to_owned).collect();
            self.effects.push(Effect::Watch(self.changes.watched.iter().cloned().collect()));
        }
    }

    /// 開いているファイルが外で変わっていないか、裏で調べる。
    pub(crate) fn check_files(&mut self) {
        if self.changes.checking.is_some() {
            self.changes.again = true;
            return;
        }
        let known = self.buffers.iter().filter_map(|(id, b)| Some((id, b.path.clone()?, b.stamp?)));
        let known = known.filter(|(_, path, _)| !paths::is_network(&path.to_string_lossy()));
        let (asked, paths): (Vec<_>, Vec<_>) = known.map(|(id, path, stamp)| ((id, stamp), path)).unzip();
        if asked.is_empty() {
            return;
        }
        self.changes.checking = Some(asked);
        self.start(Task::Stat(paths), None, |e, answer, _| {
            let Reply::States(states) = answer.reply else { return };
            for ((id, stamp), state) in e.changes.checking.take().into_iter().flatten().zip(states) {
                e.compare(id, stamp, state);
            }
            if std::mem::take(&mut e.changes.again) {
                e.check_files();
            }
        });
    }

    fn compare(&mut self, id: BufferId, asked: FileStamp, state: FileState) {
        // 調べている間に自分で書いたのなら、古い答え
        let is_busy = self.is_saving(id) || self.is_loading(id);
        let Some(buffer) = self.buffers.get(id).filter(|b| b.stamp == Some(asked) && !is_busy) else {
            return;
        };
        let outside = match state {
            FileState::Unknown => return,
            FileState::Missing => Outside::Gone,
            FileState::Present(now) if now == asked => Outside::Same,
            FileState::Present(_) => Outside::Changed,
        };
        let Some(path) = buffer.path.clone() else { return };
        if outside == Outside::Changed && self.settings().auto_revert_clean && !buffer.is_modified() {
            let request = self.start(Task::Load { path }, Some(id), |e, answer, _| e.loaded_again(answer));
            self.changes.loading.insert(id, request);
        } else {
            self.mark_outside(id, outside);
        }
    }

    fn is_loading(&self, id: BufferId) -> bool {
        self.changes.loading.get(&id).is_some_and(|request| self.jobs.is_running(*request))
    }

    fn loaded_again(&mut self, answer: Answer) {
        let (Some(id), Reply::Loaded(result)) = (answer.owner, answer.reply) else { return };
        self.changes.loading.remove(&id);
        let is_clean = self.buffers.get(id).is_some_and(|b| !b.is_modified()) && !self.is_saving(id);
        match result {
            Ok(loaded) if is_clean => self.take_in(id, loaded),
            Err(OpenError::NotFound) => self.mark_outside(id, Outside::Gone),
            Ok(_) | Err(_) => self.mark_outside(id, Outside::Changed),
        }
        // 読んでいる間に、また変わったかもしれない
        self.check_files();
    }

    fn take_in(&mut self, id: BufferId, loaded: LoadedFile) {
        self.replace_with(id, loaded);
        if self.notes.echo.is_none() {
            let name = self.buffers[id].name.clone();
            self.echo(format!("Reloaded {name}: it changed on disk"));
        }
    }

    /// 印を付ける。変わったときだけ知らせる。
    pub(crate) fn mark_outside(&mut self, id: BufferId, outside: Outside) {
        let Some(buffer) = self.buffers.get_mut(id).filter(|b| b.outside != outside) else { return };
        buffer.outside = outside;
        let name = &buffer.name;
        let message = match outside {
            Outside::Same => return,
            Outside::Changed => format!("{name} changed on disk; M-x revert-buffer to read it again"),
            Outside::Gone => format!("{name} is no longer on disk"),
        };
        self.echo(message);
    }
}
