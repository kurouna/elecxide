//! リポジトリの構成。守る理由は docs/ARCHITECTURE.md の 2 と 9。

use std::fs;
use std::path::{Path, PathBuf};

fn sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut paths = Vec::new();
    for entry in fs::read_dir(&crates).expect("crates").flatten() {
        walk(&entry.path().join("src"), &mut paths);
    }
    assert!(paths.len() > 30, "ソースが見つからない");
    paths
        .into_iter()
        .map(|p| {
            (
                p.strip_prefix(&crates).expect("under crates").to_owned(),
                fs::read_to_string(&p).expect("utf-8"),
            )
        })
        .collect()
}

/// `needles` のどれかを含むのは、`allowed` のクレートだけ。
fn only_in(allowed: &[&str], needles: &[&str]) {
    let bad: Vec<_> = sources()
        .into_iter()
        .filter(|(path, _)| !allowed.iter().any(|a| path.starts_with(a)))
        .filter(|(_, s)| {
            s.lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .any(|l| needles.iter().any(|n| l.contains(n)))
        })
        .map(|(path, _)| path)
        .collect();
    assert!(bad.is_empty(), "{needles:?} は {allowed:?} だけに置く: {bad:?}");
}

#[test]
fn os_branches_live_in_platform() {
    only_in(
        &["platform", "testkit"],
        &["cfg(windows", "cfg(target_os", "cfg!(windows", "cfg!(target_os", "cfg(unix"],
    );
}

#[test]
fn unsafe_code_lives_in_platform() {
    only_in(&["platform", "testkit"], &["unsafe {", "unsafe fn", "unsafe extern"]);
}

#[test]
fn the_ui_library_is_used_only_by_the_ui() {
    only_in(&["ui-gpui", "app"], &["gpui::", "use gpui"]);
}

#[test]
fn the_editor_does_not_touch_the_outside_world() {
    only_in(
        &["platform", "host", "ui-gpui", "app", "testkit"],
        &["std::fs", "std::process", "std::thread", "std::net", "Instant::now", "SystemTime::now"],
    );
}

#[test]
fn tests_are_separated_from_sources() {
    only_in(&["testkit"], &["#[cfg(test)]", "#[test]"]);
}
