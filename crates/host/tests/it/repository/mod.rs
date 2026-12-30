//! 元: elecxzy `electron/main/gitHead.test.ts`

mod git_process;

use std::fs;
use std::path::Path;

use host::repository::project;

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(path, content).expect("write");
}

fn label(dir: &Path) -> Option<String> {
    project(dir).head.map(|h| h.to_string())
}

#[test]
fn the_branch_is_read_from_the_nearest_tree() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (root, inner) = (dir.path(), dir.path().join("src/deep"));
    fs::create_dir_all(&inner).expect("dir");
    write(&root.join(".git/HEAD"), "ref: refs/heads/main\n");
    let found = project(&inner);
    assert_eq!((found.root.as_path(), found.git_dir), (root, Some(root.join(".git"))));
    assert_eq!(label(&inner).as_deref(), Some("main"));
    write(&root.join(".git/HEAD"), &"x".repeat(5000));
    assert_eq!(label(&inner), None, "大きすぎるものは読まない");
}

#[test]
fn a_git_file_points_to_the_real_place() {
    let dir = tempfile::tempdir().expect("temp dir");
    let tree = dir.path().join("tree");
    write(&dir.path().join("store/HEAD"), "ref: refs/heads/side");
    write(&tree.join(".git"), "gitdir: ../store\n");
    assert_eq!(label(&tree).as_deref(), Some("side"));
    // 触れば認証情報を送ることになる
    for target in [r"\\host\share", "//host/share", r"\\?\UNC\host\share", "nowhere", ""] {
        write(&tree.join(".git"), &format!("gitdir: {target}"));
        assert_eq!(project(&tree).git_dir, None, "{target}");
    }
}
