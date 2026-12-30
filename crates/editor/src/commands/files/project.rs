//! プロジェクトのファイルを名前で開く。一覧は裏で作り、届いた分から選べる。

use std::path::{MAIN_SEPARATOR_STR, PathBuf};

use constants::listing::CANDIDATE_MAX;

use crate::command::{Accepts, ArgSpec, Ask, Candidate, CommandSpec, Picker, Source};
use crate::commands::TEXT;
use crate::editor::Editor;
use crate::event::{FileList, Reply, Task};
use crate::input::completion;
use crate::outside::files::{OpenPlan, OpenUse, Pane};

/// 届いているファイル。
#[derive(Debug, Default)]
pub(crate) struct Project {
    root: PathBuf,
    /// `/` 区切りの、根からのパス。
    files: Vec<String>,
}

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[CommandSpec::new(
    "project-find-file",
    "Open a file of this project by typing parts of its name",
    TEXT,
    |c| {
        let path = c.editor.features.project.root.join(c.arg(0).replace('/', MAIN_SEPARATOR_STR));
        let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
        c.editor.start_opening(OpenPlan { path, usage });
        Ok(())
    },
)
.args(&[ArgSpec::new(Source::Pick(&FILES), |_| "Find file in project: ".into()).prepare(|e| {
    let dir = e.base_dir();
    e.features.project = Project::default();
    Some(e.start(Task::ListFiles { dir }, None, |e, answer, _| {
        if let Reply::Files(list) = answer.reply {
            let is_last = !e.jobs.is_running(answer.request);
            e.files_found(list, is_last);
        }
    }))
})])];

const FILES: Picker = Picker {
    history: "",
    candidates: |ask: &Ask<'_>, typed| {
        let files = ask.editor.features.project.files.iter().map(String::as_str);
        let found = completion::narrow(files, typed, ask.editor.settings().case_sensitive_search);
        found.take(CANDIDATE_MAX).map(Candidate::from).collect()
    },
    accepts: Accepts::Selected,
    select: |_, _, _| Some(0),
};

impl Editor {
    fn files_found(&mut self, list: FileList, is_last: bool) {
        let project = &mut self.features.project;
        project.root = list.root;
        project.files.extend(list.files);
        if let Some(mb) = self.mode.prompt_mut() {
            mb.completed_at = None;
            mb.notice = match project.files.len() {
                0 if is_last => Some("[No files found in the project]".into()),
                n if list.is_cut => Some(format!("[first {n} files]")),
                _ => None,
            };
        }
    }
}
