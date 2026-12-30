//! 裏の仕事と、その返事。

use std::cell::RefCell;

use editor::{GrepQuery, Reply, Task};
use git::Operation;
use host::worker::tasks;

/// 仕事が返した、返事の数と、最後のものか。
fn replies(task: &Task) -> Vec<bool> {
    let said = RefCell::new(Vec::new());
    tasks::run(task, None, &crate::stopped(), |_: Reply, done| said.borrow_mut().push(done));
    said.into_inner()
}

/// 途中までの結果や終わりの知らせを待つ人がいるので、始まる前に止めた仕事も、最後の返事を 1 つだけ返す。
#[test]
fn a_task_stopped_before_it_starts_still_answers_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.txt"), "x").expect("write");
    let root = dir.path().to_owned();
    let query = GrepQuery {
        pattern: "x".into(),
        literal: true,
        case_sensitive: true,
        files: String::new(),
        dir: root.clone(),
    };
    let operation = Operation::Commit { message: "x".into() };
    for task in [
        Task::Grep(query),
        Task::Git { root: root.clone(), is_trusted: true, operation },
        Task::Shell { dir: root.clone() },
        Task::ListFiles { dir: root.clone() },
        Task::Compare { old: "a".into(), new: "b".into(), options: compare::Options::default() },
        Task::CompareFolders { old: root.clone(), new: root.clone() },
        Task::Stat(vec![root]),
    ] {
        assert_eq!(replies(&task), [true], "{task:?}");
    }
}
