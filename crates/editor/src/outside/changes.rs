//! 外での変更に気付き、取り込む。
//!
//! 開いているファイルのあるフォルダを見張り、何かあれば裏でファイルの様子を見る。書き換えていないバッファは
//! 読み直し、書き換えているものは印を付けるだけにする。どちらの版を残すかは、使う人が決める。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use constants::files::RECHECK;

use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Effect, FileState, LoadedFile, OpenError, Reply, Request, Task};
use crate::model::buffer::{BufferId, FileStamp, Outside};
use crate::model::revision::Revision;
use crate::outside::jobs::Answer;

#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// 見張るよう頼んだフォルダ。
    watched: BTreeSet<PathBuf>,
    /// 調べているファイルと、頼んだときに知っていた様子。
    checking: Option<Vec<(BufferId, FileStamp)>>,
    /// 調べている間に、また変わったかもしれない。
    again: bool,
    /// 後で調べるのを待っている。
    later: Option<Request>,
}

impl Editor {
    /// 見張るフォルダを、今開いているものに合わせる。
    pub(crate) fn keep_watch(&mut self) {
        let files = self.buffers.iter().filter(|(_, b)| b.path.is_some()).filter_map(|(_, b)| b.dir());
        let used = self.buffers.iter().filter_map(|(_, b)| self.projects.get(b.dir()?));
        let repositories = used.filter_map(|p| p.git_dir.as_deref());
        let dirs = files.chain(repositories).chain(self.tree_dirs()).filter(|dir| !paths::is_network(dir));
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
        let known = known.filter(|(_, path, _)| !paths::is_network(path));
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
            FileState::Missing | FileState::Folder => Outside::Gone,
            FileState::Present(now) if now == asked => Outside::Same,
            FileState::Present(_) => Outside::Changed,
        };
        let is_wanted = self.settings().auto_revert_clean && !buffer.is_modified();
        match state {
            // 1 度読めなかったものは、また変わるまで読まない
            FileState::Present(now)
                if outside == Outside::Changed && is_wanted && buffer.tried != Some(now) =>
            {
                self.buffers.get_mut(id).into_iter().for_each(|b| b.tried = Some(now));
                self.load_again(id);
            }
            _ => self.mark_outside(id, outside),
        }
    }

    fn load_again(&mut self, id: BufferId) {
        let Some(buffer) = self.buffers.get(id) else { return };
        if let Some(path) = buffer.path.clone() {
            let task = Task::Reload { path, basis: buffer.basis() };
            self.read_for(id, task, |e, answer, _| e.loaded_again(answer));
        }
    }

    fn loaded_again(&mut self, answer: Answer) {
        let (Some(id), Reply::Reloaded(result)) = (answer.owner, answer.reply) else { return };
        let is_clean = self.buffers.get(id).is_some_and(|b| !b.is_modified()) && !self.is_saving(id);
        match result {
            // 読んでいる間に編集して、戻すか保存していた
            Ok(loaded) if is_clean && !self.fits(id, &loaded) => return self.load_again(id),
            Ok(loaded) if is_clean => self.take_in(id, loaded),
            Err(OpenError::NotFound) => self.mark_outside(id, Outside::Gone),
            Ok(_) | Err(_) => self.mark_outside(id, Outside::Changed),
        }
        self.check_later();
    }

    /// 読んでいる間にまた変わったかもしれないので、少し後で見る。
    fn check_later(&mut self) {
        if self.changes.later.is_none() {
            let later = self.wait(RECHECK, |e, _, _| {
                e.changes.later = None;
                e.check_files();
            });
            self.changes.later = Some(later);
        }
    }

    fn take_in(&mut self, id: BufferId, loaded: LoadedFile<Box<Revision>>) {
        if let Some(locked) = self.replace_with(id, loaded) {
            self.echo(locked);
        } else if self.notes.echo.is_none() {
            let name = self.buffers[id].name.clone();
            self.echo(format!("Reloaded {name}: it changed on disk"));
        }
    }

    /// 自分で消した。知っていることなので、知らせない。
    pub(crate) fn mark_thrown_away(&mut self, path: &Path) {
        for (_, buffer) in self.buffers.iter_mut() {
            if buffer.path.as_deref().is_some_and(|p| paths::below(p, path, &self.env).is_some()) {
                buffer.outside = Outside::Gone;
            }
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
