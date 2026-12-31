//! 元: elecxzy `src/utils/diff/dirDiff.test.ts`、`electron/main/DiffService.test.ts`

use std::fs;
use std::path::Path;

use editor::{FileState, FolderComparison, Likeness};
use host::folders::Listing;
use host::process::control::Control;
use host::{files, folders};
use tempfile::TempDir;

fn tree(files: &[(&str, &[u8])]) -> TempDir {
    let dir = tempfile::tempdir().expect("dir");
    for (name, content) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, content).expect("write");
    }
    dir
}

fn compare(old: &Path, new: &Path) -> FolderComparison {
    folders::compare(old, new, &Control::default()).expect("compare")
}

fn marks(found: &FolderComparison) -> Vec<(&str, Likeness)> {
    found.files.iter().map(|(name, likeness)| (name.as_str(), *likeness)).collect()
}

#[test]
fn files_are_paired_by_name_and_compared_by_content() {
    let long = vec![b'x'; 100_000];
    let mut last = long.clone();
    *last.last_mut().expect("byte") = b'y';
    let a = tree(&[
        ("same.bin", &long),
        ("last.bin", &long),
        ("size.txt", b"1"),
        ("sub/gone.txt", b""),
        (".git/config", b"a"),
        ("node_modules/x/index.js", b"a"),
    ]);
    let b = tree(&[("same.bin", &long), ("last.bin", &last), ("size.txt", b"12"), ("sub/日本.txt", b"")]);
    let found = compare(a.path(), b.path());
    let expected = [
        ("last.bin", Likeness::Differs),
        ("same.bin", Likeness::Same),
        ("size.txt", Likeness::Differs),
        ("sub/gone.txt", Likeness::OnlyOld),
        ("sub/日本.txt", Likeness::OnlyNew),
    ];
    assert_eq!((marks(&found), found.is_cut), (expected.to_vec(), false));
}

/// フォルダと同じ名前のファイルや、輪になったリンクで迷わない。
#[test]
fn links_are_not_followed() {
    let a = tree(&[("d/x.txt", b"1")]);
    let b = tree(&[("d", b"1")]);
    #[cfg(windows)]
    {
        let link = a.path().join("loop");
        let mut make = std::process::Command::new("cmd");
        make.args(["/c", "mklink", "/J"]).arg(&link).arg(a.path());
        assert!(make.output().expect("mklink").status.success());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(a.path(), a.path().join("loop")).expect("link");
    let expected = [("d", Likeness::OnlyNew), ("d/x.txt", Likeness::OnlyOld)];
    assert_eq!(marks(&compare(a.path(), b.path())), expected);

    // たどらなかったものと同じ名前の中身は、片方にしか無いとは言えない
    let b = tree(&[("d/x.txt", b"1"), ("loop/y.txt", b"1")]);
    let expected = [("d/x.txt", Likeness::Same), ("loop/y.txt", Likeness::Unknown)];
    assert_eq!(marks(&compare(a.path(), b.path())), expected);
}

/// 見られなかった所にあるかもしれないものを、無いとは言わない。
#[test]
fn what_was_not_seen_is_not_missing() {
    let closed = |name: &str| Listing { closed: [name.to_owned()].into(), ..Listing::default() };
    assert!(!Listing::default().may_hide("a/b.txt"));
    // いちばん上のフォルダの中身を、読み切れなかった
    assert!(closed("").may_hide("x.txt") && closed("").may_hide("a/b.txt"));
    // ファイルかフォルダかも分からない
    let at = closed("a/b");
    assert!(at.may_hide("a/b") && at.may_hide("a/b/c.txt") && at.may_hide("a/b/c/d.txt"));
    assert!(!at.may_hide("a") && !at.may_hide("a/bc.txt") && !at.may_hide("b/a/b"));
    assert!(Listing { is_cut: true, ..Listing::default() }.may_hide("x.txt"), "上限より先");
}

#[test]
fn a_folder_that_cannot_be_read_is_told() {
    let a = tree(&[]);
    let missing = a.path().join("none");
    let told = folders::compare(a.path(), &missing, &Control::default()).expect_err("missing");
    assert!(told.starts_with(&format!("Cannot read {}", missing.display())), "{told}");
    assert_eq!(folders::compare(a.path(), a.path(), &crate::stopped()).map(|f| f.files.len()), Ok(0));
}

#[test]
fn a_folder_is_told_from_a_file() {
    let a = tree(&[("x.txt", b"")]);
    assert_eq!(files::state(a.path()), FileState::Folder);
    assert!(matches!(files::state(&a.path().join("x.txt")), FileState::Present(_)));
    assert_eq!(files::state(&a.path().join("none")), FileState::Missing);
}

/// 片方で読めなかったフォルダの中は、もう片方にしか無いとは言えない。
#[test]
fn what_is_inside_an_unreadable_folder_is_not_known() {
    let files: &[(&str, &[u8])] = &[("x.txt", b"1"), ("sub/a.txt", b"1"), ("sub/deep/b.txt", b"1")];
    let (a, b) = (tree(files), tree(files));
    let sub = a.path().join("sub");
    let found = super::unlisted(&sub, || {
        // 管理者には効かない
        fs::read_dir(&sub).is_err().then(|| [compare(a.path(), b.path()), compare(b.path(), a.path())])
    });
    let unknown = ["sub/", "sub/a.txt", "sub/deep/b.txt"].map(|name| (name, Likeness::Unknown));
    let expected: Vec<_> = unknown.into_iter().chain([("x.txt", Likeness::Same)]).collect();
    found.iter().flatten().for_each(|found| assert_eq!(marks(found), expected));
}

/// git のワークツリーでは `.git` がファイルになる。比べないフォルダとは、名前が同じだけで、片方にしか無いのではない。
#[test]
fn a_file_named_like_a_skipped_folder_is_not_known() {
    let (a, b) = (tree(&[(".git", b"gitdir: x")]), tree(&[(".git/config", b"a")]));
    let expected = [(".git", Likeness::Unknown)];
    assert_eq!(marks(&compare(a.path(), b.path())), expected);
    assert_eq!(marks(&compare(b.path(), a.path())), expected);
    assert_eq!(marks(&compare(a.path(), tree(&[]).path())), [(".git", Likeness::OnlyOld)]);
}
