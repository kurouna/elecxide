//! ファイルの属するプロジェクト。フォルダごとに裏で調べ、答えを覚えておく。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::editor::Editor;
use crate::event::{Project, Reply, Request, Task};
use crate::model::buffer::Buffer;
use crate::outside::paths;

#[derive(Debug, Default)]
struct Known {
    /// 調べ直す間は、前の答えを使う。
    project: Option<Project>,
    asked: Option<Request>,
    is_stale: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Projects {
    all: BTreeMap<PathBuf, Known>,
    /// 答えが変わるたびに増える。
    pub version: u64,
}

impl Projects {
    pub fn of(&self, dir: &Path) -> Option<&Project> {
        self.all.get(dir)?.project.as_ref()
    }

    pub fn git_dirs(&self) -> impl Iterator<Item = &Path> {
        self.all.values().filter_map(|k| k.project.as_ref()?.git_dir.as_deref())
    }

    /// 外で変わったかもしれない。次に使うときに調べ直す。
    pub fn doubt(&mut self) {
        self.all.values_mut().for_each(|k| k.is_stale = true);
    }
}

impl Editor {
    /// 見えているファイルのプロジェクトを、まだ知らなければ調べる。
    pub(crate) fn look_around(&mut self) {
        let shown = self.windows.ids().into_iter().filter_map(|id| self.windows.view(id));
        let dirs = shown.filter_map(|v| self.buffers[v.buffer].dir().map(Path::to_owned));
        for dir in dirs.collect::<Vec<_>>() {
            let known = self.projects.all.get(&dir);
            let is_known = known.is_some_and(|k| k.asked.is_some() || !k.is_stale);
            if is_known || paths::is_network(&dir.to_string_lossy()) {
                continue;
            }
            let request = self.start(Task::Project { dir: dir.clone() }, None, |e, answer, _| {
                let Reply::Project(project) = answer.reply else { return };
                let mut all = e.projects.all.values_mut();
                if let Some(known) = all.find(|k| k.asked == Some(answer.request)) {
                    known.asked = None;
                    e.projects.version += u64::from(known.project.as_ref() != Some(&project));
                    known.project = Some(project);
                }
            });
            let known = self.projects.all.entry(dir).or_default();
            (known.asked, known.is_stale) = (Some(request), false);
        }
    }

    pub(crate) fn branch_of(&self, buffer: &Buffer) -> Option<String> {
        let dir = buffer.dir().filter(|_| self.settings().show_git_branch)?;
        self.projects.of(dir)?.head.as_ref().map(ToString::to_string)
    }
}
