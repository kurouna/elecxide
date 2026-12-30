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

/// 作業ツリーに書いてある先を、触ってよいか確かめずに見ない。
#[test]
fn what_a_repository_names_is_read_through_one_door() {
    let all = sources();
    let (path, source) =
        all.iter().find(|(path, _)| path.ends_with("host/src/repository/mod.rs")).expect("repository");
    for direct in ["fs::", ".exists()", ".is_dir()", "canonicalize"] {
        assert!(!source.contains(direct), "{}: {direct} ではなく `local` を使う", path.display());
    }
}

#[test]
fn the_ui_library_is_used_only_by_the_ui() {
    only_in(&["ui-gpui", "app"], &["gpui::", "use gpui"]);
}

/// プラグインを動かす仕組みを替えるとき、書き直すのは 1 つのクレートだけで済む。
#[test]
fn the_plugin_engine_is_known_to_one_crate() {
    only_in(&["wasm"], &["wasmtime::", "use wasmtime"]);
    only_in(&["wasm", "host/src/plugins"], &["wasm::"]);
}

#[test]
fn the_translation_engine_is_known_to_one_place() {
    only_in(&["plamo", "host/src/translation"], &["plamo::"]);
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

/// 1 つのファイルの行数の上限。近づいたら、役割ごとに分ける。
const LINES_MAX: usize = 1000;

#[test]
fn no_file_grows_huge() {
    let lines = |s: &str| s.lines().count();
    let huge = sources().into_iter().filter(|(_, s)| lines(s) > LINES_MAX);
    let huge: Vec<_> = huge.map(|(path, s)| (path, lines(&s))).collect();
    assert!(huge.is_empty(), "{LINES_MAX} 行を超えている: {huge:?}");
}

/// 1 つのフォルダに並べるソースの数の上限。超える前に、役割ごとのフォルダに分ける。
const FILES_MAX: usize = 15;

#[test]
fn no_folder_grows_crowded() {
    let mut folders = std::collections::BTreeMap::new();
    for (path, _) in sources() {
        *folders.entry(path.parent().expect("folder").to_owned()).or_insert(0) += 1;
    }
    let crowded: Vec<_> = folders.into_iter().filter(|(_, n)| *n > FILES_MAX).collect();
    assert!(crowded.is_empty(), "{FILES_MAX} 個を超えている: {crowded:?}");
}

/// クレートごとの、使ってよいこのリポジトリのクレート。
const MAY_USE: &[(&str, &[&str])] = &[
    ("constants", &[]),
    ("text", &["constants"]),
    ("compare", &["constants", "text"]),
    ("shell", &["constants"]),
    ("style", &["constants"]),
    ("document", &["constants", "style", "text"]),
    ("html", &["constants", "document", "style", "text"]),
    ("markdown", &["constants", "document", "html", "style", "text"]),
    ("mermaid", &["document", "style"]),
    ("agent", &["compare", "constants", "document", "style"]),
    ("acp", &["agent"]),
    ("translate", &["constants"]),
    ("plamo", &["constants", "translate"]),
    ("plugin", &["constants", "text"]),
    ("wasm", &["constants", "plugin"]),
    ("transform", &["constants", "text"]),
    ("calc", &["constants"]),
    ("settings", &["constants", "effects", "style"]),
    ("effects", &["constants", "style"]),
    ("syntax", &["constants", "style", "text"]),
    ("platform", &[]),
    ("git", &["constants"]),
    (
        "editor",
        &[
            "agent",
            "calc",
            "compare",
            "constants",
            "document",
            "git",
            "plugin",
            "settings",
            "shell",
            "style",
            "text",
            "transform",
            "translate",
        ],
    ),
    (
        "host",
        &[
            "acp",
            "agent",
            "compare",
            "constants",
            "document",
            "editor",
            "git",
            "html",
            "markdown",
            "mermaid",
            "plamo",
            "platform",
            "plugin",
            "settings",
            "shell",
            "style",
            "syntax",
            "text",
            "translate",
            "wasm",
        ],
    ),
    ("ui-gpui", &["constants", "editor", "effects", "host", "platform", "settings", "style"]),
    ("app", &["host", "platform", "ui-gpui"]),
    ("testkit", &["agent", "compare", "document", "editor", "git", "html", "markdown", "settings", "text"]),
];

#[test]
fn crates_depend_in_one_direction() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = 0;
    for entry in fs::read_dir(&crates).expect("crates").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(manifest) = fs::read_to_string(entry.path().join("Cargo.toml")) else { continue };
        let (_, allowed) = MAY_USE.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
        let section = manifest.split("\n[").find_map(|s| s.strip_prefix("dependencies]"));
        let used = section.unwrap_or_default().lines().filter_map(|l| l.split(['.', ' ']).next());
        for used in used.filter(|u| MAY_USE.iter().any(|(n, _)| n == u)) {
            assert!(allowed.contains(&used), "{name} から {used} は使わない");
        }
        found += 1;
    }
    assert_eq!(found, MAY_USE.len());
}
