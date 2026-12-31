//! ファイルの属するプロジェクト。フォルダごとに裏で調べ、答えを覚えておく。

use std::path::Path;

use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Project, Reply, Task};
use crate::model::buffer::Buffer;
use crate::outside::lookup::Lookup;

pub(crate) type Projects = Lookup<Project>;

impl Editor {
    /// 見えているファイルのプロジェクトを、まだ知らなければ調べる。
    pub(crate) fn look_around(&mut self) {
        let shown = self.windows.ids().into_iter().filter_map(|id| self.windows.view(id));
        let dirs = shown.filter_map(|v| self.buffers[v.buffer].dir()).chain([self.dir_shown()]);
        let wanted = dirs.filter(|d| self.projects.wants(*d) && !paths::is_network(d));
        for dir in wanted.map(Path::to_owned).collect::<std::collections::BTreeSet<_>>() {
            let request = self.start(Task::Project { dir: dir.clone() }, None, |e, answer, _| {
                if let Reply::Project(project) = answer.reply {
                    e.projects.answered(answer.request, project);
                }
            });
            self.projects.asked(dir, request);
        }
    }

    /// 本文のペインで見ているファイルのフォルダ。ファイルでなければ、`current_dir`。
    pub(crate) fn dir_shown(&self) -> &Path {
        self.buffers[self.windows.target_view().buffer].dir().unwrap_or_else(|| self.current_dir())
    }

    pub(crate) fn branch_of(&self, buffer: &Buffer) -> Option<String> {
        let dir = buffer.dir().filter(|_| self.settings().show_git_branch)?;
        self.projects.get(dir)?.head.as_ref().map(ToString::to_string)
    }
}
