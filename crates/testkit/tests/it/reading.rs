//! 構成を調べるための、ソースと `Cargo.toml` の粗い読み方。

/// コメントを除いたもの。
pub fn code(source: &str) -> String {
    let line = |line: &str| match line.trim_start().starts_with("//") {
        true => String::new(),
        false => line.split(" // ").next().unwrap_or_default().to_owned(),
    };
    source.lines().map(line).collect::<Vec<_>>().join("\n")
}

pub fn words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|word| !word.is_empty())
}

/// `from` の開き括弧に合う閉じ括弧までの、中身。
fn inside(code: &str, from: usize) -> &str {
    let mut depth = 0;
    for (i, c) in code[from..].char_indices() {
        match c {
            '(' | '{' => depth += 1,
            ')' | '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &code[from + 1..from + i];
        }
    }
    &code[from + 1..]
}

/// `cfg(…)`、`cfg!(…)`、`cfg_attr(…)` の中身。
pub fn conditions(code: &str) -> impl Iterator<Item = &str> {
    ["cfg(", "cfg!(", "cfg_attr("].into_iter().flat_map(move |start| {
        code.match_indices(start).map(move |(at, _)| inside(code, at + start.len() - 1))
    })
}

pub fn branches_on_os(code: &str) -> bool {
    let is_os = |word| matches!(word, "windows" | "unix" | "target_os" | "target_family" | "target_env");
    conditions(code).any(|condition| words(condition).any(is_os))
        || paths(code).any(|p| ["std::os::", "std::env::consts"].iter().any(|os| p.starts_with(os)))
}

/// `use` で持ち込む名前を、`{ }` を開いて並べたもの。
pub fn imports(code: &str) -> Vec<String> {
    fn spread(before: &str, tree: &str, out: &mut Vec<String>) {
        let (mut depth, mut start) = (0, 0);
        let mut parts = Vec::new();
        for (i, c) in tree.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(&tree[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        parts.push(&tree[start..]);
        for part in parts.into_iter().map(str::trim).filter(|part| !part.is_empty()) {
            match part.find('{') {
                Some(open) => spread(&format!("{before}{}", part[..open].trim()), inside(part, open), out),
                None => out.push(format!("{before}{}", part.trim_end_matches("::self"))),
            }
        }
    }
    let mut out = Vec::new();
    for (at, _) in code.match_indices("use ") {
        let is_statement = code[..at].trim_end_matches(' ').ends_with(['\n', ')', ';', '{', 'b']) || at == 0;
        if let Some((tree, _)) = code[at + 4..].split_once(';').filter(|_| is_statement) {
            spread("", tree, &mut out);
        }
    }
    out
}

/// 持ち込むものと、その場で書いてある `std::…`。
fn paths(code: &str) -> impl Iterator<Item = String> {
    let direct = code.match_indices("std::").map(|(at, _)| {
        let end = code[at..].find(|c: char| !c.is_alphanumeric() && c != '_' && c != ':');
        code[at..end.map_or(code.len(), |end| at + end)].to_owned()
    });
    imports(code).into_iter().chain(direct.collect::<Vec<_>>())
}

/// ディスク、プロセス、時計などに触る。`Path` は、文字を扱うだけに見えて、ディスクを見に行くものも持っている。
pub fn touches_the_outside(code: &str) -> bool {
    const MODULES: &[&str] = &["std::fs", "std::process", "std::thread", "std::net", "std::env", "std::os"];
    const DISK: &[&str] = &[
        "exists",
        "try_exists",
        "is_file",
        "is_symlink",
        "canonicalize",
        "metadata",
        "symlink_metadata",
        "read_dir",
        "read_link",
    ];
    let is_module = |path: &str| {
        MODULES
            .iter()
            .any(|m| path.strip_prefix(m).is_some_and(|rest| rest.is_empty() || rest.starts_with("::")))
    };
    // `is_dir` は、自分の項目にもよくある名前なので、呼び出しだけを見る
    let is_called =
        |name: &str| code.contains(&format!(".{name}()")) || code.contains(&format!("Path::{name}"));
    paths(code).any(|path| is_module(&path))
        || DISK.iter().chain(&["is_dir"]).any(|name| is_called(name))
        || ["Instant::now", "SystemTime::now"].iter().any(|clock| code.contains(clock))
}

/// 出来上がりに入るか、組み立てに使うクレート。試験だけで使うものは除く。
pub fn dependencies(manifest: &str) -> Vec<String> {
    let mut used = Vec::new();
    for section in format!("\n{manifest}").split("\n[").skip(1) {
        let Some((name, body)) = section.split_once(']') else { continue };
        let name = name.trim();
        // `[dependencies.editor]` の形
        if let Some((_, one)) = name.rsplit_once("dependencies.").filter(|(kind, _)| !kind.ends_with("dev-"))
        {
            used.push(one.trim_matches('"').to_owned());
        }
        if name.ends_with("dependencies") && !name.ends_with("dev-dependencies") {
            let named =
                |line: &str| line.split(['.', ' ', '=']).next().map(|n| n.trim_matches('"').to_owned());
            used.extend(body.lines().filter_map(named).filter(|n| !n.is_empty() && !n.starts_with('#')));
        }
        // 別の名前で使っても、元の名前は `package` にある
        let packages =
            body.split("package").skip(1).filter(|_| !name.contains("dev-") && name.contains("depend"));
        used.extend(packages.filter_map(|rest| Some(rest.split('"').nth(1)?.to_owned())));
    }
    used
}

#[test]
fn branches_are_seen_however_they_are_written() {
    for branch in [
        "#[cfg(windows)]",
        "#[cfg(not(windows))]",
        "#[cfg(any(\n    test,\n    target_os = \"linux\",\n))]",
        "#[cfg_attr(windows, path = \"a.rs\")]",
        "if cfg!(all(debug_assertions, unix)) {}",
        "use std::os::windows::fs::MetadataExt;",
        "use std::{io, os::unix::fs::PermissionsExt};",
    ] {
        assert!(branches_on_os(&code(branch)), "{branch}");
    }
    for other in ["// cfg(windows)", "#[cfg(test)] mod windows;", "f(cfg!(debug_assertions), windows)"] {
        assert!(!branches_on_os(&code(other)), "{other}");
    }
}

#[test]
fn unsafe_is_a_word() {
    let has = |source: &str| words(&code(source)).any(|word| word == "unsafe");
    for bad in [
        "unsafe impl Send for A {}",
        "unsafe { f() }",
        "pub unsafe fn f()",
        "unsafe trait T {}",
        "#[unsafe(no_mangle)]",
    ] {
        assert!(has(bad), "{bad}");
    }
    assert!(!has("#![forbid(unsafe_code)] // unsafe"));
}

#[test]
fn what_touches_the_outside_is_seen() {
    for bad in [
        "use std::fs;",
        "use std::{fs, path::Path};",
        "use std::{\n    collections::BTreeMap,\n    fs::{self, File},\n};",
        "pub use std::process::Command;",
        "let a = std::env::var(\"A\");",
        "use std::{io::{self, Read}, thread};",
        "if path.exists() {}",
        "paths.filter(|p| p.is_dir())",
        "paths.iter().any(Path::is_file)",
        "let now = Instant::now();",
    ] {
        assert!(touches_the_outside(&code(bad)), "{bad}");
    }
    for fine in [
        "use std::path::Path;",
        "use std::{fmt, io};",
        "if entry.is_dir {}",
        "// std::fs",
        "use crate::std_fs;",
    ] {
        assert!(!touches_the_outside(&code(fine)), "{fine}");
    }
}

#[test]
fn every_kind_of_dependency_is_seen() {
    let manifest = "[package]\nname = \"a\"\n\n[dependencies]\none.workspace = true\n\n[build-dependencies]\ntwo = \"1\"\n\n\
        [target.'cfg(windows)'.dependencies]\nthree = { path = \"x\" }\nother = { package = \"four\", path = \"y\" }\n\n\
        [dependencies.five]\npath = \"z\"\n\n[dev-dependencies]\nsix.workspace = true\n\n\
        [target.'cfg(unix)'.dev-dependencies]\nseven = \"1\"\n";
    assert_eq!(dependencies(manifest), ["one", "two", "three", "other", "four", "five"]);
}
