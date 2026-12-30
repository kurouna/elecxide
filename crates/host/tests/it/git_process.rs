//! 本物の git を、一時フォルダの保管庫で動かす。元: elecxzy `electron/main/GitService.test.ts`

use std::fs;
use std::path::Path;
use std::process::Command;

use git::{Change, Operation, Status, commits, file_changes, safety};
use host::git_process;
use host::search::Stop;
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(dir).output().expect("git");
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// `a.txt` を 1 度記録した保管庫。
fn repository() -> TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    git(dir.path(), &["init", "-q", "-b", "main"]);
    // 使う人の設定によらないようにする
    let settings = [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ];
    settings.iter().for_each(|(key, value)| git(dir.path(), &["config", key, value]));
    fs::write(dir.path().join("a.txt"), "one\ntwo\n").expect("write");
    run(dir.path(), true, Operation::Commit { message: "最初\n\n本文".into() }).expect("commit");
    dir
}

fn run(dir: &Path, is_trusted: bool, operation: Operation) -> Result<String, String> {
    git_process::run(dir, is_trusted, &operation, &Stop::new(false))
}

fn changes(dir: &Path) -> Vec<(String, Change)> {
    let status = Status::parse(&run(dir, false, Operation::Status).expect("status"));
    status.entries.into_iter().map(|e| (e.path, e.change)).collect()
}

fn diff(path: &str, commit: Option<&str>, is_new: bool) -> Operation {
    Operation::Diff { commit: commit.map(str::to_owned), path: path.into(), is_new }
}

#[test]
fn changes_are_seen_recorded_and_taken_back() {
    let dir = repository();
    let root = dir.path();
    assert_eq!(changes(root), []);
    fs::write(root.join("a.txt"), "one\n二\n").expect("write");
    fs::create_dir(root.join("d")).expect("dir");
    fs::write(root.join("d").join("[b] c.txt"), "new\n").expect("write");
    let listed = [("a.txt".to_owned(), Change::Modified), ("d/[b] c.txt".to_owned(), Change::Untracked)];
    assert_eq!(changes(root), listed);

    for is_trusted in [false, true] {
        let text = run(root, is_trusted, diff("a.txt", None, false)).expect("diff");
        assert!(text.ends_with("@@ -1,2 +1,2 @@\n one\n-two\n+二\n"), "{text}");
        let text = run(root, is_trusted, diff("d/[b] c.txt", None, true)).expect("diff");
        assert!(text.ends_with("@@ -0,0 +1 @@\n+new\n"), "{text}");
    }
    run(root, true, Operation::Restore { path: "a.txt".into() }).expect("restore");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "one\ntwo\n");

    run(root, true, Operation::Commit { message: "# 二つ目".into() }).expect("commit");
    assert_eq!(changes(root), []);
    let log = commits(&run(root, false, Operation::Log { count: 10 }).expect("log"));
    let subjects: Vec<_> = log.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["# 二つ目", "最初"], "# で始まる行も残る");
    let files =
        file_changes(&run(root, false, Operation::Files { commit: log[0].id.clone() }).expect("files"));
    assert_eq!((files.len(), files[0].path.as_str(), files[0].change), (1, "d/[b] c.txt", Change::Added));
    let text = run(root, false, diff("a.txt", Some(&log[1].id), false)).expect("show");
    assert!(text.ends_with("+one\n+two\n"), "最初のコミットも見られる: {text}");
}

#[test]
fn a_new_file_can_be_forgotten() {
    let dir = repository();
    fs::write(dir.path().join("b.txt"), "b").expect("write");
    git(dir.path(), &["add", "b.txt"]);
    assert_eq!(changes(dir.path()), [("b.txt".to_owned(), Change::Added)]);
    run(dir.path(), true, Operation::Forget { path: "b.txt".into(), from: None }).expect("rm");
    assert_eq!(changes(dir.path()), [("b.txt".to_owned(), Change::Untracked)]);
}

#[test]
fn a_renamed_file_can_go_back() {
    let dir = repository();
    git(dir.path(), &["mv", "a.txt", "b.txt"]);
    let status = Status::parse(&run(dir.path(), false, Operation::Status).expect("status"));
    let entry = &status.entries[0];
    assert_eq!((entry.change, entry.from.as_deref()), (Change::Renamed, Some("a.txt")));
    let forget = Operation::Forget { path: entry.path.clone(), from: entry.from.clone() };
    run(dir.path(), true, forget).expect("forget");
    assert_eq!(changes(dir.path()), [("b.txt".to_owned(), Change::Untracked)]);
    assert!(dir.path().join("a.txt").exists());
}

#[test]
fn tags_and_branches_go_to_the_remote() {
    let (dir, remote) = (repository(), tempfile::tempdir().expect("temp dir"));
    let root = dir.path();
    assert!(run(root, true, Operation::Push { publish: None }).expect_err("push").starts_with("fatal:"));
    git(remote.path(), &["init", "-q", "--bare"]);
    git(root, &["remote", "add", "origin", &remote.path().to_string_lossy()]);
    run(root, true, Operation::Push { publish: Some("main".into()) }).expect("publish");
    run(root, true, Operation::Tag { name: "v1".into() }).expect("tag");
    run(root, true, Operation::PushTags).expect("push tags");
    run(root, true, Operation::Pull).expect("pull");
    fs::write(root.join("a.txt"), "x").expect("write");
    run(root, true, Operation::Commit { message: "x".into() }).expect("commit");
    let status = Status::parse(&run(root, false, Operation::Status).expect("status"));
    assert_eq!((status.upstream.as_deref(), status.ahead, status.behind), (Some("origin/main"), 1, 0));
    run(root, true, Operation::Push { publish: None }).expect("push");
    let log = commits(&run(root, false, Operation::Log { count: 2 }).expect("log"));
    assert!(log[1].refs.contains(&"tag: v1".to_owned()), "{:?}", log[1].refs);
}

/// 見るだけで何かを実行するよう仕込んだ保管庫。
#[test]
fn an_untrusted_repository_runs_nothing() {
    let dir = repository();
    let root = dir.path();
    let refused = run(root, false, Operation::Commit { message: "x".into() });
    assert_eq!(refused, Err(safety::NOT_TRUSTED.into()));

    let marker = root.join("ran");
    let evil = "echo x > ran; cat";
    fs::write(root.join(".gitattributes"), "* filter=x diff=x\n").expect("write");
    fs::write(root.join("a.txt"), "changed").expect("write");
    git(root, &["config", "core.fsmonitor", evil]);
    git(root, &["config", "diff.external", evil]);
    assert_eq!(changes(root).len(), 2, "止められるものだけなら見せる");
    run(root, false, diff("a.txt", None, false)).expect("diff");
    assert!(!marker.exists());

    git(root, &["config", "filter.x.clean", evil]);
    git(root, &["config", "diff.x.textconv", evil]);
    let refused = run(root, false, Operation::Status).expect_err("refused");
    assert_eq!(refused, "Not trusted: its settings can run commands (diff.x.textconv, filter.x.clean)");
    run(root, false, diff("a.txt", None, false)).expect_err("refused");
    let log = commits(&run(root, false, Operation::Log { count: 1 }).expect("log"));
    run(root, false, diff("a.txt", Some(&log[0].id), false)).expect("履歴は見せる");
    assert!(!marker.exists());
}

#[test]
fn a_place_without_git_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert!(run(&dir.path().join("none"), false, Operation::Status).is_err());
    assert!(run(Path::new(r"\\host\share"), false, Operation::Status).is_err());
}
