//! リポジトリの構成。守る理由は docs/ARCHITECTURE.md の 2 と 9。

mod agent;
mod licenses;
mod platforms;
mod reading;

use std::fs;
use std::path::{Path, PathBuf};

use reading::{branches_on_os, code, conditions, dependencies, touches_the_outside, words};

/// 各クレートの `folder` にあるソース。
fn sources(folder: &str) -> Vec<(PathBuf, String)> {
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
        walk(&entry.path().join(folder), &mut paths);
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

/// `is_found` に当てはまるのは、`allowed` のクレートだけ。
fn only_in(allowed: &[&str], what: &str, is_found: impl Fn(&str) -> bool) {
    let bad: Vec<_> = sources("src")
        .into_iter()
        .filter(|(path, _)| !allowed.iter().any(|a| path.starts_with(a)))
        .filter(|(_, source)| is_found(&code(source)))
        .map(|(path, _)| path)
        .collect();
    assert!(bad.is_empty(), "{what} は {allowed:?} だけに置く: {bad:?}");
}

#[test]
fn os_branches_live_in_platform() {
    only_in(&["platform", "testkit"], "OS ごとの分岐", branches_on_os);
}

/// `cfg` で分けなくても、OS の呼び口や道具を名指しすれば、ほかの OS では動かない。
#[test]
fn what_only_one_os_has_is_named_in_platform() {
    const CRATES: &[&str] = &["windows_sys", "libc", "objc2", "winreg"];
    const TOOLS: &[&str] =
        &["cmd.exe", "explorer.exe", "powershell.exe", "xdg-open", "APPDATA", "USERPROFILE"];
    let calls = |code: &str| words(code).any(|word| CRATES.contains(&word));
    let is_found = |code: &str| calls(code) || TOOLS.iter().any(|tool| code.contains(tool));
    only_in(&["platform", "testkit"], "1 つの OS にしか無いもの", is_found);
}

/// `editor` の中の、フォルダごとの使ってよいもの。どれも、画面と機能 (`commands`) を知らない。
///
/// ここに無いもの (`commands` とフォルダに属さないファイル) は、束ねる側なので何を使ってもよい。
const FOLDERS: &[(&str, &[&str])] = &[
    ("environment", &[]),
    // `command` は、一覧の行を選んだときにすることの型 (`Thing`) のため
    ("model", &["command", "environment"]),
    ("window", &["model"]),
    // `input` は、打鍵の型 (`Chord`) のため
    ("event", &["extension", "input", "model", "window"]),
    ("search", &["event", "model", "window"]),
    ("display", &["command", "editor", "environment", "event", "input", "model", "outside", "window"]),
    ("outside", &["editor", "environment", "event", "input", "model", "window"]),
];

#[test]
fn folders_of_the_editor_depend_one_way() {
    let mut seen = std::collections::BTreeSet::new();
    let mut wrong = Vec::new();
    for (path, source) in sources("src") {
        let path = path.to_string_lossy().replace('\\', "/");
        let Some((_, inside)) = path.split_once("editor/src/") else { continue };
        let Some(&(folder, may_use)) = FOLDERS.iter().find(|(f, _)| inside.starts_with(&format!("{f}/")))
        else {
            continue;
        };
        seen.insert(folder);
        for used in source.split("crate::").skip(1) {
            let used = used.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or_default();
            if used != folder && !may_use.contains(&used) {
                wrong.push(format!("{inside}: crate::{used}"));
            }
        }
    }
    assert_eq!(seen.len(), FOLDERS.len(), "見つからないフォルダがある");
    assert!(wrong.is_empty(), "使ってはいけない向き: {wrong:#?}");
}

/// 画面と外の世界との受け渡しが、`Editor` のメソッドを通して機能に尋ねること。コマンドの型は使わない。
///
/// 足すのは、機能に尋ねるほかにないときだけ。増えていくようなら、機能の側から登録させる。
const ASKED: &[(&str, &[&str])] = &[
    (
        "display",
        &[
            "agent_choices",
            "agent_notice",
            "agent_title",
            "diff_label",
            "expansion",
            "is_copied",
            "item_here",
            "no_candidates",
            "panel_pin",
            "preview_label",
            "suggestion",
        ],
    ),
    (
        "outside",
        &[
            "doubt_changes",
            "end_waiting",
            "files_moved",
            "is_macro_waiting",
            "keep_origin",
            "opens_as_workspace",
            "outline_found",
            "quit_plugin",
            "release",
            "restore_folders",
            "restore_panels",
            "select_in_tree",
            "stop_sweep",
            "sweep_opened",
            "tree_dirs",
            "tree_moved",
            "tree_renamed",
            "visit_dir",
            "workspace_loaded",
        ],
    ),
    ("environment", &[]),
    ("event", &[]),
    ("model", &[]),
    ("window", &[]),
    ("search", &[]),
];

#[test]
fn features_are_asked_only_what_is_listed() {
    let inside: Vec<_> = sources("src")
        .into_iter()
        .filter_map(|(path, source)| {
            let path = path.to_string_lossy().replace('\\', "/");
            Some((path.split_once("editor/src/")?.1.to_owned(), code(&source)))
        })
        .collect();
    let named = |source: &str, head: &str| -> std::collections::BTreeSet<String> {
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        let after = source.split(head).skip(1);
        after.map(|s| s.split(|c| !is_name(c)).next().unwrap_or_default().to_owned()).collect()
    };
    let is_feature = |path: &str| path.starts_with("commands/");
    let shared = |source: &str| ["pub(crate) fn ", "pub fn "].map(|head| named(source, head));
    let theirs = inside.iter().filter(|(p, _)| is_feature(p)).flat_map(|(_, s)| shared(s)).flatten();
    let others: Vec<_> =
        inside.iter().filter(|(p, _)| !is_feature(p)).flat_map(|(_, s)| named(s, "fn ")).collect();
    let only_theirs: std::collections::BTreeSet<_> = theirs.filter(|name| !others.contains(name)).collect();
    for (folder, listed) in ASKED {
        let sources = inside.iter().filter(|(path, _)| path.starts_with(&format!("{folder}/")));
        let asked: std::collections::BTreeSet<_> =
            sources.flat_map(|(_, s)| named(s, ".")).filter(|name| only_theirs.contains(name)).collect();
        assert_eq!(asked.iter().map(String::as_str).collect::<Vec<_>>(), *listed, "{folder}");
    }
}

#[test]
fn unsafe_code_lives_in_platform() {
    // `grammars` は、C で書いた文法を名指しするだけ
    // CSP の言葉は、Rust の `unsafe` ではない
    let is_unsafe = |code: &str| words(&code.replace("'unsafe-inline'", "")).any(|word| word == "unsafe");
    only_in(&["platform", "grammars", "testkit"], "unsafe", is_unsafe);
}

/// 作業ツリーに書いてある先を、触ってよいか確かめずに見ない。
#[test]
fn what_a_repository_names_is_read_through_one_door() {
    let all = sources("src");
    let (path, source) =
        all.iter().find(|(path, _)| path.ends_with("host/src/repository/mod.rs")).expect("repository");
    for direct in ["fs::", ".exists()", ".is_dir()", "canonicalize"] {
        assert!(!source.contains(direct), "{}: {direct} ではなく `local` を使う", path.display());
    }
}

#[test]
fn the_ui_library_is_used_only_by_the_ui() {
    only_in(&["ui-gpui", "app"], "gpui", |code| words(code).any(|word| word == "gpui"));
}

/// プラグインを動かす仕組みを替えるとき、書き直すのは 1 つのクレートだけで済む。
#[test]
fn the_plugin_engine_is_known_to_one_crate() {
    only_in(&["wasm"], "wasmtime", |code| words(code).any(|word| word == "wasmtime"));
    only_in(&["wasm", "host/src/plugins"], "wasm", |code| code.contains("wasm::"));
}

#[test]
fn the_translation_engine_is_known_to_one_place() {
    only_in(&["plamo", "host/src/translation"], "plamo", |code| code.contains("plamo::"));
}

#[test]
fn the_editor_does_not_touch_the_outside_world() {
    only_in(&["platform", "host", "ui-gpui", "app", "testkit"], "外の世界に触るもの", touches_the_outside);
}

#[test]
fn tests_are_separated_from_sources() {
    let is_test =
        |code: &str| code.contains("#[test]") || conditions(code).any(|c| words(c).any(|w| w == "test"));
    only_in(&["testkit"], "試験", is_test);
}

/// 1 つのファイルの行数の上限。近づいたら、役割ごとに分ける。
const LINES_MAX: usize = 1000;

#[test]
fn no_file_grows_huge() {
    let lines = |s: &str| s.lines().count();
    let huge = sources("src").into_iter().filter(|(_, s)| lines(s) > LINES_MAX);
    let huge: Vec<_> = huge.map(|(path, s)| (path, lines(&s))).collect();
    assert!(huge.is_empty(), "{LINES_MAX} 行を超えている: {huge:?}");
}

/// 1 つのフォルダに並べるソースの数の上限。超える前に、役割ごとのフォルダに分ける。
const FILES_MAX: usize = 15;

#[test]
fn no_folder_grows_crowded() {
    let mut folders = std::collections::BTreeMap::new();
    for (path, _) in sources("src") {
        *folders.entry(path.parent().expect("folder").to_owned()).or_insert(0) += 1;
    }
    let crowded: Vec<_> = folders.into_iter().filter(|(_, n)| *n > FILES_MAX).collect();
    assert!(crowded.is_empty(), "{FILES_MAX} 個を超えている: {crowded:?}");
}

/// クレートごとの、使ってよいこのリポジトリのクレート。
const MAY_USE: &[(&str, &[&str])] = &[
    ("constants", &[]),
    ("diff", &[]),
    ("text", &["constants", "diff"]),
    ("compare", &["constants", "diff", "text"]),
    ("shell", &["constants"]),
    ("style", &["constants"]),
    ("document", &["constants", "style", "text"]),
    ("html", &["constants", "document", "style", "text"]),
    ("markdown", &["constants", "document", "html", "style", "text"]),
    ("mermaid", &["document", "style"]),
    ("paper", &["constants", "document", "style", "text"]),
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
    ("grammars", &[]),
    ("syntax", &["constants", "grammars", "style", "text"]),
    ("platform", &["constants"]),
    ("stopwatch", &["platform"]),
    ("git", &["constants"]),
    ("lexicon", &["constants", "text"]),
    ("migemo", &["constants", "text"]),
    ("workspace", &[]),
    (
        "editor",
        &[
            "agent",
            "calc",
            "compare",
            "constants",
            "document",
            "git",
            "lexicon",
            "migemo",
            "paper",
            "plugin",
            "settings",
            "shell",
            "style",
            "text",
            "transform",
            "translate",
            "workspace",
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
            "lexicon",
            "markdown",
            "mermaid",
            "paper",
            "plamo",
            "migemo",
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
        for used in dependencies(&manifest).iter().filter(|u| MAY_USE.iter().any(|(n, _)| n == u)) {
            assert!(allowed.contains(&&**used), "{name} から {used} は使わない");
        }
        found += 1;
    }
    assert_eq!(found, MAY_USE.len());
}

/// 解析器を替えるときに見る所を、1 つのフォルダに収める。
#[test]
fn only_one_folder_knows_the_parser() {
    let folder = Path::new("syntax/src/tree_sitter");
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../syntax/Cargo.toml");
    let used = dependencies(&fs::read_to_string(manifest).expect("manifest"));
    let is_grammar = |name: &String| name == "grammars" || !MAY_USE.iter().any(|(ours, _)| ours == name);
    let grammars = used.iter().filter(|name| is_grammar(name));
    let grammars: Vec<_> =
        grammars.map(|name| name.replace('-', "_")).filter(|name| name != "tree_sitter").collect();
    assert!(grammars.iter().any(|name| name == "arborium_vim"), "{grammars:?}");
    let uses = |source: &str| {
        let code = code(source);
        code.contains("::tree_sitter::") || words(&code).any(|word| grammars.iter().any(|g| g == word))
    };
    let (inside, outside): (Vec<_>, Vec<_>) = sources("src")
        .into_iter()
        .filter(|(_, source)| uses(source))
        .map(|(path, _)| path)
        .partition(|path| path.starts_with(folder));
    assert!(!inside.is_empty() && outside.is_empty(), "{outside:?}");
}

/// 計算の量を壁の時計で測ると、ほかの試験で混んでいるだけで落ちる。`stopwatch` で測る。
///
/// 待つことを試すクレートは、壁の時計でよい。
#[test]
fn computing_is_not_measured_by_the_clock_on_the_wall() {
    const WAITING: &[&str] = &["app", "host", "platform", "stopwatch", "testkit", "ui-gpui", "wasm"];
    let bad: Vec<_> = sources("tests")
        .into_iter()
        .filter(|(path, _)| !WAITING.iter().any(|name| path.starts_with(name)))
        .filter(|(_, source)| words(&code(source)).any(|word| word == "Instant" || word == "SystemTime"))
        .map(|(path, _)| path)
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}
