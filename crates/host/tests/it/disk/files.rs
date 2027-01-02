//! 元: elecxzy `electron/main/atomicWrite.test.ts`、`fileHandlers.test.ts`。一時フォルダの実ファイルを使う。

use std::fs;
use std::path::{Path, PathBuf};

use editor::{DirEntry, OpenError, Renamed, SaveError, SaveGuard, SaveRequest};
use host::files::{create, list, load, put, rename, replace, save};
use text::LineEnding;

use super::unlisted;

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

/// 途中で元のファイルが無くなったら、一時ファイルが残っている唯一の写し。
#[test]
fn the_only_copy_left_is_not_removed() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    fs::write(&path, "old").expect("write");
    let old = fs::metadata(&path).expect("metadata");
    let refuse = || Err(std::io::Error::other("refused"));
    replace(&path, b"new", Some(&old), |_, _| refuse()).expect_err("refused");
    assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1, "元があれば、一時ファイルは要らない");
    let lose = |_: &Path, target: &Path| fs::remove_file(target).and_then(|()| refuse());
    let error = replace(&path, b"new", Some(&old), lose).expect_err("refused").to_string();
    let left = fs::read_dir(dir.path()).expect("dir").next().expect("a copy").expect("entry").path();
    assert_eq!(fs::read(&left).expect("read"), b"new");
    assert!(error.contains(&left.display().to_string()), "{error}");
}

/// フォルダの名前へは書けない。上書きするかを尋ねても、答えようが無い。
#[test]
fn a_folder_is_not_a_place_to_write() {
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("kept.txt"), "kept").expect("write");
    for guard in [SaveGuard::Absent, SaveGuard::Overwrite] {
        let refused = save(&request(dir.path(), "x", guard)).err();
        assert!(matches!(&refused, Some(SaveError::Other(why)) if why.contains("folder")), "{refused:?}");
    }
    assert_eq!(fs::read_to_string(dir.path().join("kept.txt")).expect("read"), "kept");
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

/// 同じファイルを同時に書いても、どれか 1 つの内容になる。前に残った一時ファイルにも邪魔されない。
#[test]
fn saving_at_the_same_time_never_mixes() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    let texts: Vec<String> = (0..8).map(|n| n.to_string().repeat(200_000)).collect();
    for _ in 0..5 {
        std::thread::scope(|scope| {
            for text in &texts {
                scope.spawn(|| {
                    // 置き換える瞬間が重なると、OS が断ることはある
                    let _ = save(&request(&path, text, SaveGuard::Overwrite));
                });
            }
        });
        let written = fs::read_to_string(&path).expect("read");
        assert!(texts.contains(&written), "{} bytes", written.len());
        assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
    }
}

#[test]
fn a_file_with_the_longest_name_can_be_saved() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a".repeat(250));
    save(&request(&path, "x", SaveGuard::Absent)).expect("saved");
    assert_eq!(fs::read_to_string(&path).expect("read"), "x");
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
    assert_eq!(rename(&at("sub"), &at("SUB")), moved(at("SUB")), "フォルダの大文字と小文字だけの違い");
    assert_eq!(fs::read_to_string(at("SUB").join("A.txt")).expect("read"), "a");
    assert!(rename(&at("SUB"), &at("SUB")).is_err(), "同じ名前");
}

/// 行き先が、書き方の違う別のものなら、置き換えない。
#[test]
fn renaming_to_another_spelling_of_the_target_of_a_link() {
    let dir = tempfile::tempdir().expect("dir");
    let (real, link) = (dir.path().join("real"), dir.path().join("link"));
    fs::create_dir(&real).expect("mkdir");
    crate::repository::link_folder(&link, &real);
    let other = dir.path().join("REAL");
    if other.exists() {
        // フォルダの中へ移す。リンクが `real` に置き換わることはない
        assert_eq!(rename(&link, &other), Ok(Renamed { path: other.join("link"), moved: true }));
        assert!(fs::symlink_metadata(&real).expect("metadata").is_dir());
    }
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

/// `from` が `to` へのリンクだと、どちらも同じファイルに見える。
#[test]
fn renaming_a_link_does_not_replace_its_target() {
    let dir = tempfile::tempdir().expect("dir");
    let (file, link) = (dir.path().join("a.txt"), dir.path().join("link.txt"));
    fs::write(&file, "a").expect("write");
    if !crate::link_file(&link, &file) {
        return;
    }
    assert!(rename(&link, &file).is_err());
    let other = dir.path().join("A.txt");
    assert!(!other.exists() || rename(&link, &other).is_err(), "大文字と小文字だけの違い");
    assert_eq!(fs::read_to_string(&file).expect("read"), "a");
    assert!(fs::symlink_metadata(&file).expect("metadata").is_file(), "リンクに置き換わらない");
}

/// 保存で変わるのは中身だけ。作った日時も、利用者の付けた印も残る。
#[cfg(windows)]
#[test]
fn saving_keeps_what_belongs_to_the_file() {
    use std::os::windows::fs::MetadataExt;

    use editor::FileState;
    use host::files::state;
    // 260 文字を超えるパスを、そのままでは受け取らない API がある
    for depth in [0, 4] {
        let dir = tempfile::tempdir().expect("dir");
        let folder = (0..depth).fold(dir.path().to_owned(), |at, _| at.join("x".repeat(70)));
        fs::create_dir_all(&folder).expect("dir");
        let file = folder.join("a.txt");
        fs::write(&file, "old").expect("write");
        // 代替データストリーム。インターネットから来た印などが入る
        let stream = folder.join("a.txt:mark");
        fs::write(&stream, "kept").expect("write a stream");
        if depth == 0 {
            let hide = std::process::Command::new("attrib").arg("+h").arg(&file).status().expect("attrib");
            assert!(hide.success());
        }
        let before = fs::metadata(&file).expect("metadata");
        std::thread::sleep(std::time::Duration::from_millis(20));

        let saved = save(&request(&file, "new", SaveGuard::Overwrite)).expect("saved");
        let after = fs::metadata(&file).expect("metadata");
        assert_eq!(fs::read_to_string(&file).expect("read"), "new");
        assert_eq!(fs::read_to_string(&stream).expect("the stream"), "kept");
        assert_eq!(after.file_attributes() & 0x2, before.file_attributes() & 0x2, "隠しファイルのまま");
        assert_eq!(after.creation_time(), before.creation_time());
        assert_eq!(FileState::Present(saved.stamp), state(&file), "自分の書いたものだと分かる");
        assert_eq!(fs::read_dir(&folder).expect("list").count(), 1, "一時ファイルを残さない");
    }
}

/// 書き方だけが違う同じものか確かめられなければ、あるものは上書きしない。
#[test]
fn what_cannot_be_told_apart_is_not_replaced() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (from, to) = (dir.path().join("a.txt"), dir.path().join("A.txt"));
    fs::write(&to, "keep").expect("write");
    // 大文字と小文字を区別しない所では、同じもの
    if !from.exists() {
        fs::write(&from, "new").expect("write");
    }
    let said = unlisted(dir.path(), || {
        if fs::read_dir(dir.path()).is_ok() {
            return None; // 管理者には効かない
        }
        Some(rename(&from, &to))
    });
    if let Some(said) = said {
        assert!(said.is_err_and(|reason| reason.contains("already exists")));
        assert_eq!(fs::read_to_string(&to).expect("read"), "keep");
    }
}

/// 端末のようなものは、読み終わりが来ないことがある。
#[test]
fn only_ordinary_files_are_opened() {
    let device = if cfg!(windows) { r"\\.\NUL" } else { "/dev/null" };
    assert!(load(Path::new(device)).is_err());
}

/// 名前で終わらないパス。
#[test]
fn a_place_without_a_name_is_not_a_new_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (file, sub) = (dir.path().join("a.txt"), dir.path().join("sub"));
    fs::create_dir(&sub).expect("mkdir");
    fs::write(&file, "kept").expect("write");
    // `sub/..` は、`a.txt` のあるフォルダ
    assert!(rename(&file, &sub.join("..")).is_err());
    assert!(rename(&sub.join(".."), &dir.path().join("new")).is_err());
    assert_eq!(fs::read_to_string(&file).expect("read"), "kept");
}

/// 文字コードを直して書いている間にも、ほかのプログラムは書く。
#[test]
fn a_file_changed_while_saving_is_not_overwritten() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    let save_late = |guard| {
        put(&path, guard, || {
            fs::write(&path, "outside").expect("write");
            Ok(b"mine".to_vec())
        })
    };
    assert_eq!(save_late(SaveGuard::Absent).err(), Some(SaveError::Conflict));
    fs::write(&path, "one").expect("write");
    let seen = load(&path).expect("loaded").stamp;
    assert_eq!(save_late(SaveGuard::Unchanged(seen)).err(), Some(SaveError::Conflict));
    assert_eq!(fs::read_to_string(&path).expect("read"), "outside");
    assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1, "一時ファイルを残さない");
    save_late(SaveGuard::Overwrite).expect("saved");
    assert_eq!(fs::read_to_string(&path).expect("read"), "mine");
}

/// 書く印はあっても、自分には書けないファイル。フォルダに書けるからといって、置き換えない。
#[cfg(unix)]
#[test]
fn a_file_of_others_is_not_replaced() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    fs::write(&path, "theirs").expect("write");
    if fs::metadata(&path).expect("metadata").uid() == 0 {
        // root には、どれも書ける
        return;
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o464)).expect("mode");
    assert!(load(&path).expect("loaded").read_only);
    let refused = save(&request(&path, "mine", SaveGuard::Overwrite)).err();
    assert!(matches!(&refused, Some(SaveError::Other(why)) if why.contains("read-only")), "{refused:?}");
    assert_eq!(fs::read_to_string(&path).expect("read"), "theirs");
}

/// 置き換えを待たされるのは、ほかのプログラムが書いている最中のことが多い。離されたら、もう 1 度見る。
#[cfg(windows)]
#[test]
fn a_file_written_while_waiting_is_not_overwritten() {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    fs::write(&path, "one").expect("write");
    let seen = load(&path).expect("loaded").stamp;
    // 読ませるが、消させない
    let mut held = fs::File::options().write(true).share_mode(1).open(&path).expect("hold");
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(constants::files::BUSY_WAIT);
            held.write_all(b"outside").expect("write");
        });
        assert_eq!(
            save(&request(&path, "mine", SaveGuard::Unchanged(seen))).err(),
            Some(SaveError::Conflict)
        );
    });
    assert_eq!(fs::read_to_string(&path).expect("read"), "outside");
}

/// 書く権利の無いファイルを、フォルダに書けるからと置き換えない。
#[cfg(windows)]
#[test]
fn a_file_that_may_only_be_read_is_not_replaced() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    fs::write(&path, "theirs").expect("write");
    let me = std::env::var("USERNAME").expect("a user");
    let limited = std::process::Command::new("icacls")
        .arg(&path)
        .args(["/inheritance:r", "/grant:r", &format!("{me}:R")])
        .output()
        .expect("icacls");
    assert!(limited.status.success(), "{limited:?}");
    assert!(load(&path).expect("loaded").read_only);
    let refused = save(&request(&path, "mine", SaveGuard::Overwrite)).err();
    assert!(matches!(&refused, Some(SaveError::Other(why)) if why.contains("read-only")), "{refused:?}");
    assert_eq!(fs::read_to_string(&path).expect("read"), "theirs");
}
