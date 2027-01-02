//! プロジェクトのファイルを名前で開く。一覧は裏で作り、届いた分から選べる。

use std::path::{MAIN_SEPARATOR_STR, PathBuf};

use crate::command::{Accepts, ArgSpec, Ask, CommandSpec, Picker, Source};
use crate::commands::TEXT;
use crate::commands::prompt::{files_came, narrowed};
use crate::event::{Reply, Task};
use crate::outside::files::OpenPlan;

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
        c.editor.start_opening(OpenPlan::here(path));
        Ok(())
    },
)
.args(&[ArgSpec::new(Source::Pick(&FILES), |_| "Find file in project: ".into()).prepare(|e| {
    let dir = e.base_dir();
    e.features.project = Project::default();
    Some(e.start(Task::ListFiles { dir, is_whole_project: true }, None, |e, answer, _| {
        if let Reply::Files(list) = answer.reply {
            let project = &mut e.features.project;
            project.root.clone_from(&list.root);
            let notice = files_came(&mut project.files, list, answer.is_last, "in the project");
            e.candidates_came(answer.request, notice);
        }
    }))
})])];

const FILES: Picker = Picker {
    history: "",
    candidates: |ask: &Ask<'_>, typed| narrowed(&ask.editor.features.project.files, ask, typed),
    accepts: Accepts::Selected,
    select: |_, _, _| Some(0),
};
