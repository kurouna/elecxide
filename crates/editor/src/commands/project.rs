//! プロジェクトのファイルを名前で開く。一覧は裏で作り、届いた分から選べる。

use std::path::{MAIN_SEPARATOR_STR, PathBuf};

use constants::listing::CANDIDATE_MAX;

use super::NONE;
use crate::command::{Accepts, ArgSpec, Ask, Candidate, CommandSpec, Picker, Source};
use crate::editor::Editor;
use crate::event::{FileList, Request, Task};
use crate::files::{OpenPlan, OpenUse, Pane};
use crate::input::completion;

/// 届いているファイル。
#[derive(Debug, Default)]
pub(crate) struct Project {
    request: Option<Request>,
    root: PathBuf,
    /// `/` 区切りの、根からのパス。
    files: Vec<String>,
}

pub(super) const COMMANDS: &[CommandSpec] = &[CommandSpec::new(
    "project-find-file",
    "Open a file of this project by typing parts of its name",
    NONE,
    |c| {
        let path = c.editor.project.root.join(c.arg(0).replace('/', MAIN_SEPARATOR_STR));
        let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
        c.editor.start_opening(OpenPlan { path, usage });
        Ok(())
    },
)
.args(&[ArgSpec::new(Source::Pick(&FILES), |_| "Find file in project: ".into()).prepare(|e| {
    let dir = e.base_dir();
    let request = e.start(Task::ListFiles { dir });
    e.project = Project { request: Some(request), ..Project::default() };
    Some(request)
})])];

const FILES: Picker = Picker {
    history: "",
    candidates: |ask: &Ask<'_>, typed| {
        let files = ask.editor.project.files.iter().map(String::as_str);
        let found = completion::narrow(files, typed, ask.editor.options.case_sensitive_search);
        found.take(CANDIDATE_MAX).map(Candidate::from).collect()
    },
    accepts: Accepts::Selected,
    select: |_, _, _| Some(0),
};

impl Editor {
    pub(crate) fn files_found(&mut self, request: Request, list: FileList) {
        if self.project.request != Some(request) {
            return;
        }
        self.project.root = list.root;
        self.project.files.extend(list.files);
        if let Some(mb) = self.mode.prompt_mut() {
            mb.completed_at = None;
            mb.notice = match list.end {
                Some(_) if self.project.files.is_empty() => Some("[No files found in the project]".into()),
                Some(true) => Some(format!("[first {} files]", self.project.files.len())),
                _ => None,
            };
        }
    }
}
