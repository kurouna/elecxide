//! 元: elecxzy `electron/main/gitHead.test.ts`

mod git_process;

use std::fs;
use std::path::Path;

use host::local;
use host::repository::{is_self_contained, project};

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
    // 触れば認証情報を送ることになる。どれも、この計算機には無い
    for target in [r"\\host\share", "//host/share", r"\\?\UNC\host\share", "nowhere", ""] {
        write(&tree.join(".git"), &format!("gitdir: {target}"));
        assert_eq!(project(&tree).git_dir, None, "{target}");
    }
}

/// ネットワークの上と同じ書き方で、この計算機のフォルダを指す。触れば中身が読めてしまう。
pub fn like_a_share(dir: &Path) -> std::path::PathBuf {
    let lead = if cfg!(windows) { r"\\.\" } else { "/" };
    let mut path = std::ffi::OsString::from(lead);
    path.push(dir);
    path.into()
}

/// リンクを含まない書き方。macOS の一時フォルダは、リンク (`/var`) の先にある。
pub fn without_links(dir: &Path) -> std::path::PathBuf {
    if cfg!(windows) { dir.to_owned() } else { fs::canonicalize(dir).expect("canonical") }
}

#[test]
fn nothing_is_read_on_a_share() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir.path().join(".git"), "gitdir: store\n");
    write(&dir.path().join("store/HEAD"), "ref: refs/heads/main\n");
    assert_eq!(label(dir.path()).as_deref(), Some("main"));
    let share = like_a_share(dir.path());
    assert!(share.join(".git").exists(), "触れば読める");
    let found = project(&share);
    assert_eq!((&found.root, &found.git_dir, &found.head), (&share, &None, &None));
    assert!(!is_self_contained(&share, &|| false));
    // 触っても結果に出ないことがあるので、入口も確かめる
    assert!(
        local::metadata(&share).is_none()
            && !local::is_dir(&share)
            && !local::has_no_links(&share, &|| false)
    );
    assert_eq!(local::read(&share.join(".git"), 100), None);
    assert!(!local::is_absent(&share.join("none")), "触れないなら、無いとは言えない");
    assert!(local::is_absent(&dir.path().join("none")));
    assert_eq!(local::dir_at(&share, "store"), None);
}

/// `at` を、フォルダ `to` へのリンクにする。
pub fn link_folder(at: &Path, to: &Path) {
    fs::create_dir_all(at.parent().expect("parent")).expect("dir");
    #[cfg(windows)]
    let is_made = {
        // ジャンクションは、開発者モードでなくても作れる。`/` は指示と取り違えられる
        let at: std::path::PathBuf = at.components().collect();
        let made =
            std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).args([at.as_path(), to]).output();
        made.is_ok_and(|output| output.status.success())
    };
    #[cfg(unix)]
    let is_made = std::os::unix::fs::symlink(to, at).is_ok();
    assert!(is_made, "{}", at.display());
}

/// 書いてあるパスの途中がリンクなら、その先には触らない。
#[test]
fn a_written_path_does_not_go_through_links() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (real, tree) = (dir.path().join("real"), dir.path().join("tree"));
    write(&real.join("store/HEAD"), "ref: refs/heads/main\n");
    link_folder(&dir.path().join("link"), &real);
    for (written, expected) in [("../real/store", Some("main")), ("../link/store", None), ("../link", None)] {
        write(&tree.join(".git"), &format!("gitdir: {written}\n"));
        assert_eq!(label(&tree).as_deref(), expected, "{written}");
    }
}

/// git はリンクをたどって読む。どこにあっても、その先は確かめられない。
#[test]
fn links_inside_the_store_are_not_trusted() {
    let away = tempfile::tempdir().expect("temp dir");
    for name in ["objects", "objects/info", "objects/ab", "refs/heads/deep/er", "common"] {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = dir.path().join(".git");
        write(&store.join("HEAD"), "ref: refs/heads/main\n");
        write(&store.join("refs/heads/main"), "0\n");
        assert!(is_self_contained(dir.path(), &|| false));
        if name == "common" {
            write(&store.join("commondir"), "common\n");
        }
        link_folder(&store.join(name), away.path());
        assert!(!is_self_contained(dir.path(), &|| false), "{name}");
    }
}
