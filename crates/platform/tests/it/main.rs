#[cfg(windows)]
mod windows;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn folders_are_absolute() {
    assert!(platform::home_dir().is_absolute());
    assert!(platform::config_dir().is_absolute() && platform::config_dir().ends_with("gpuixzy"));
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

/// 子が起こしたものも、いっしょに終わる。
#[test]
fn a_whole_tree_is_ended() {
    let (program, args) = if cfg!(windows) {
        ("cmd", ["/C", "ping -n 30 127.0.0.1"])
    } else {
        ("sh", ["-c", "sleep 30; true"])
    };
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped());
    platform::hide_console(&mut command);
    let (mut child, tree) = platform::Tree::spawn(&mut command).expect("spawn");
    let mut output = child.stdout.take().expect("pipe");
    let started = Instant::now();
    tree.kill(&mut child);
    child.wait().expect("wait");
    // 孫が残っていれば、出力は閉じない
    std::io::copy(&mut output, &mut std::io::sink()).expect("read");
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
}
