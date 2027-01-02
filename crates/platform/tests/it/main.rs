#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod windows;

mod listeners;
mod process;

/// 環境が欠けていたり、相対パスだったりしても、今のフォルダから数えない。
#[test]
fn folders_are_absolute() {
    /// 環境を変えて動かし直した写しだという印。中身は、その環境。
    const AGAIN: &str = "ELECXIDE_TEST_AGAIN";
    const RELATIVE: &str = "here";
    let (home, config) = (platform::home_dir(), platform::config_dir());
    assert!(home.as_ref().is_none_or(|dir| dir.is_absolute()), "{home:?}");
    assert!(config.as_ref().is_none_or(|dir| dir.is_absolute() && dir.ends_with("elecxide")), "{config:?}");
    match std::env::var(AGAIN).as_deref() {
        Ok(RELATIVE) => return assert_eq!((home, config), (None, None), "相対パスは使わない"),
        // 空なら、書いていないのと同じにする OS と、しない OS がある
        Ok("") => return,
        // 書いていなければ、OS に尋ねる
        Ok(_) => return assert!(home.is_some() && config.is_some()),
        Err(_) => assert!(home.is_some() && config.is_some()),
    }
    for (name, value) in [(RELATIVE, Some(RELATIVE)), ("", Some("")), ("unset", None)] {
        let mut again = std::process::Command::new(std::env::current_exe().expect("this program"));
        again.args(["--exact", "folders_are_absolute"]).env(AGAIN, name);
        for variable in ["HOME", "USERPROFILE", "APPDATA", "XDG_CONFIG_HOME"] {
            match value {
                Some(value) => again.env(variable, value),
                None => again.env_remove(variable),
            };
        }
        let output = again.output().expect("run");
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && said.contains("1 passed"), "{name:?}: {said}");
    }
}

#[test]
fn plain_files_and_folders_are_not_links() {
    let dir = tempfile::tempdir().expect("temp dir");
    let kind = std::fs::symlink_metadata(dir.path()).expect("metadata").file_type();
    assert!(!platform::is_dir_link(kind, dir.path()));
}

#[test]
fn there_is_a_font() {
    assert!(!platform::FONTS.mono.is_empty() && !platform::FONTS.bars.is_empty());
}

#[test]
fn only_one_exact_path_can_be_thrown_away() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert!(platform::is_exact(&dir.path().join("a.txt")));
    for name in ["*", "?.txt", "a*", "a\0b"] {
        assert!(!platform::is_exact(&dir.path().join(name)), "{name:?}");
    }
    let root = dir.path().ancestors().last().expect("root");
    assert!(!platform::is_exact(root) && !platform::is_exact(std::path::Path::new("a.txt")));
}

/// `.html` に決めたプログラムではなく、ブラウザそのものにファイルを 1 つだけ渡す。
#[test]
fn a_page_is_given_to_the_browser() {
    let page = std::env::temp_dir().join("a b#c.html");
    let command = platform::browse_command(&page).expect("a browser");
    assert_eq!(command.get_args().collect::<Vec<_>>(), [page.as_os_str()]);
    if cfg!(windows) {
        assert!(std::path::Path::new(command.get_program()).is_file(), "{command:?}");
    }
    for odd in ["a.html", "--version", ""] {
        assert!(platform::browse_command(odd.as_ref()).is_err(), "{odd}");
    }
}

#[test]
fn secrets_differ_each_time() {
    let made: Vec<[u8; 24]> = (0..100).map(|_| platform::secret().expect("random")).collect();
    let different: std::collections::BTreeSet<_> = made.iter().collect();
    assert_eq!(different.len(), made.len());
    // どの位置も、いつも同じ値ではない
    assert!((0..24).all(|at| made.iter().any(|secret| secret[at] != made[0][at])));
}

/// 相対パスは、開く道具への指示として読まれることがある。
#[test]
fn only_an_exact_place_is_shown() {
    for path in ["a.txt", "-a", ""] {
        let refused = platform::reveal(path.as_ref()).expect_err("a relative path");
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput, "{path:?}");
    }
}

/// PDF を作れるブラウザは、在りかまで分かる。
#[test]
fn the_browser_that_makes_a_pdf_is_a_program() {
    let browser = platform::pdf_browser();
    assert!(browser.is_some() || !cfg!(windows), "Edge は Windows に初めから入っている");
    assert!(browser.is_none_or(|program| program.is_absolute() && program.is_file()));
}

/// ほかの使い手がいる PC でも、中を見られない。
#[test]
fn a_private_folder_is_made_only_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("a");
    platform::create_private_dir(&path).expect("a folder");
    assert!(platform::create_private_dir(&path).is_err());
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::MetadataExt::mode(&path.metadata().expect("metadata")) & 0o777, 0o700);
}

/// 断られたら、別の方法でも試さない。見直す間に `target` が消えていると、断ったはずのものを書いてしまう。
#[test]
fn a_refused_file_is_not_replaced_in_another_way() {
    let dir = tempfile::tempdir().expect("temp dir");
    let [new, target] = ["new", "target"].map(|name| dir.path().join(name));
    for path in [&new, &target] {
        std::fs::write(path, path.as_os_str().as_encoded_bytes()).expect("write");
    }
    let before = std::fs::read(&target).expect("read");
    // 番号 5 は、Windows では、待てば済むことのある「アクセスできない」
    for reason in [std::io::ErrorKind::AlreadyExists.into(), std::io::Error::from_raw_os_error(5)] {
        let (kind, mut reason, mut asked) = (reason.kind(), Some(reason), 0);
        let refused = platform::replace_file(&new, &target, || {
            asked += 1;
            reason.take().map_or(Ok(()), Err)
        });
        assert_eq!(refused.expect_err("refused").kind(), kind);
        assert_eq!((asked, std::fs::read(&target).expect("read")), (1, before.clone()));
    }
    assert!(new.exists());
}

/// 書けるか分からないだけなら、書けないとは言わない。
#[test]
fn what_cannot_be_asked_is_not_read_only() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("a");
    std::fs::write(&path, "a").expect("write");
    let meta = path.metadata().expect("metadata");
    for odd in [dir.path().join("none"), dir.path().join("a".repeat(5_000)), path.join("in")] {
        assert!(!platform::is_read_only(&odd, &meta), "{}", odd.display());
    }
}
