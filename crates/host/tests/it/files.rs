//! 元: elecxzy `electron/main/atomicWrite.test.ts`、`fileHandlers.test.ts`。一時フォルダの実ファイルを使う。

use std::fs;
use std::path::{Path, PathBuf};

use editor::{DirEntry, OpenError, Renamed, SaveError, SaveGuard, SaveRequest};
use host::files::{create, list, load, rename, save};
use text::LineEnding;

fn request(path: &Path, text: &str, guard: SaveGuard) -> SaveRequest {
    SaveRequest {
        path: path.into(),
        text: text.into(),
        encoding: "utf-8".into(),
        line_ending: LineEnding::CrLf,
        guard,
    }
}

#[test]
fn saving_and_loading() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("日本語.txt");
    assert_eq!(load(&path).err(), Some(OpenError::NotFound));
    let saved = save(&request(&path, "a\nb\n\nc", SaveGuard::Absent)).expect("saved");
    assert_eq!(fs::read(&path).expect("read"), b"a\r\nb\r\n\r\nc");
    let loaded = load(&path).expect("loaded");
    assert_eq!((loaded.content.as_str(), loaded.stamp), ("a\r\nb\r\n\r\nc", saved.stamp));
    assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1, "一時ファイルが残らない");
    assert_eq!(load(dir.path()).err(), Some(OpenError::IsDirectory));
}

#[test]
fn a_file_changed_outside_is_not_overwritten() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    fs::write(&path, "one").expect("write");
    let seen = load(&path).expect("loaded").stamp;
    fs::write(&path, "outside").expect("write");
    assert_eq!(save(&request(&path, "mine", SaveGuard::Unchanged(seen))).err(), Some(SaveError::Conflict));
    assert_eq!(save(&request(&path, "mine", SaveGuard::Absent)).err(), Some(SaveError::Conflict));
    assert_eq!(fs::read_to_string(&path).expect("read"), "outside");
    save(&request(&path, "mine", SaveGuard::Overwrite)).expect("saved");
    // 消えたファイルは作り直す
    let seen = load(&path).expect("loaded").stamp;
    fs::remove_file(&path).expect("remove");
    save(&request(&path, "back", SaveGuard::Unchanged(seen))).expect("saved");
    assert_eq!(fs::read_to_string(&path).expect("read"), "back");
}

#[test]
fn a_failed_save_leaves_the_file_alone() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    fs::write(&path, "old").expect("write");
    let r = SaveRequest { encoding: "shift_jis".into(), ..request(&path, "😀", SaveGuard::Overwrite) };
    assert_eq!(save(&r).err(), Some(SaveError::Unencodable(vec!['😀'])));

    let mut permissions = fs::metadata(&path).expect("metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions.clone()).expect("permissions");
    assert!(load(&path).expect("loaded").read_only);
    assert!(matches!(save(&request(&path, "new", SaveGuard::Overwrite)), Err(SaveError::Other(_))));
    assert_eq!(fs::read_to_string(&path).expect("read"), "old");
    #[expect(clippy::permissions_set_readonly_false, reason = "一時フォルダを消せるように戻す")]
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions).expect("permissions");
    assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
}

#[test]
fn folders_come_first() {
    let dir = tempfile::tempdir().expect("dir");
    for name in ["b.txt", "A.txt"] {
        fs::write(dir.path().join(name), "").expect("write");
    }
    fs::create_dir(dir.path().join("z")).expect("mkdir");
    let entry = |name: &str, is_dir| DirEntry { name: name.into(), is_dir };
    assert_eq!(list(dir.path()), [entry("z", true), entry("A.txt", false), entry("b.txt", false)]);
    assert_eq!(list(&dir.path().join("none")), []);
}

#[test]
fn renaming_moves_but_never_replaces() {
    let dir = tempfile::tempdir().expect("dir");
    let at = |name: &str| dir.path().join(name);
    fs::write(at("a.txt"), "a").expect("write");
    fs::write(at("b.txt"), "b").expect("write");
    fs::create_dir(at("sub")).expect("mkdir");
    assert!(rename(&at("a.txt"), &at("b.txt")).is_err());
    assert_eq!(fs::read_to_string(at("b.txt")).expect("read"), "b");
    let moved = |path: PathBuf| Ok(Renamed { path, moved: true });
    assert_eq!(rename(&at("a.txt"), &at("A.txt")), moved(at("A.txt")), "大文字と小文字だけの違い");
    assert_eq!(rename(&at("A.txt"), &at("sub")), moved(at("sub").join("A.txt")), "フォルダの中へ");
    assert_eq!(rename(&at("none"), &at("new")), Ok(Renamed { path: at("new"), moved: false }));
    assert!(rename(&at("none"), &at("b.txt")).is_err());
}

#[test]
fn files_and_folders_are_made_but_never_over_others() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("a").join("b.txt");
    assert_eq!(create(&file, false), Ok(file.clone()));
    fs::write(&file, "x").expect("write");
    let refused = Err(format!("File already exists: {}", file.display()));
    assert_eq!((create(&file, false), create(&file, true)), (refused.clone(), refused));
    assert_eq!(fs::read_to_string(&file).expect("read"), "x");
    let folder = dir.path().join("c");
    assert_eq!(create(&folder, true), Ok(folder.clone()));
    assert!(folder.is_dir());
}
