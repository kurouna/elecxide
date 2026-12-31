#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod windows;

mod listeners;
mod process;

#[test]
fn folders_are_absolute() {
    // 環境が欠けていたり、相対パスだったりしても、今のフォルダから数えない
    const AGAIN: &str = "GPUIXZY_TEST_AGAIN";
    let (home, config) = (platform::home_dir(), platform::config_dir());
    assert!(home.is_none_or(|dir| dir.is_absolute()));
    assert!(config.is_none_or(|dir| dir.is_absolute() && dir.ends_with("gpuixzy")));
    if std::env::var_os(AGAIN).is_some() {
        return;
    }
    assert!(platform::home_dir().is_some() && platform::config_dir().is_some());
    for value in ["", "here"] {
        let mut again = std::process::Command::new(std::env::current_exe().expect("this program"));
        again.args(["--exact", "folders_are_absolute"]).env(AGAIN, "1");
        ["HOME", "USERPROFILE", "APPDATA", "XDG_CONFIG_HOME"]
            .iter()
            .for_each(|name| _ = again.env(name, value));
        let output = again.output().expect("run");
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && said.contains("1 passed"), "{value:?}: {said}");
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
    assert!(!platform::FONTS.is_empty());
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
