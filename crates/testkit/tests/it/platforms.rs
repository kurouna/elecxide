//! どの OS のファイルにも、同じ名前のものがある。
//!
//! ほかの OS の分は、この PC ではコンパイルされない。名前の置き忘れだけは、ここで気付けるようにする。

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::licenses::root;

/// `name` を先頭に持つ、`{` から `}` までか 1 つだけの名前。
fn listed(source: &str, name: &str) -> Vec<String> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let parts = source.match_indices(name).filter(|(at, _)| !source[..*at].ends_with(is_word));
    parts
        .flat_map(|(at, _)| {
            let rest = &source[at + name.len()..];
            let all = match rest.strip_prefix('{') {
                Some(list) => list.split('}').next().unwrap_or_default(),
                None => &rest[..rest.find(|c| !is_word(c)).unwrap_or(rest.len())],
            };
            all.split(',')
                .map(|word| word.trim().to_owned())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// ファイルの外から見えるもの。
fn declared(source: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for line in source.lines().filter(|line| line.starts_with("pub")) {
        let mut words = line.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty());
        while let Some(word) = words.next() {
            if ["fn", "const", "static", "struct", "enum", "type"].contains(&word) {
                found.extend(words.next().map(str::to_owned));
                break;
            }
        }
    }
    found
}

#[test]
fn every_platform_has_the_same_names() {
    let src = root().join("crates/platform/src");
    let read = |file: &Path| fs::read_to_string(src.join(file)).unwrap_or_else(|e| panic!("{file:?}: {e}"));
    let read = |file: &str| read(Path::new(file)).replace("\r\n", "\n");
    let shared = ["unix", "tray"].map(|part| (part, declared(&read(&format!("{part}.rs")))));
    for (user, prefix, files) in [
        ("lib.rs", "os::", &["windows.rs", "linux.rs", "macos.rs"][..]),
        ("process/mod.rs", "os::", &["process/windows.rs", "process/unix.rs"]),
        ("clipboard/mod.rs", "windows::", &["clipboard/windows.rs", "clipboard/other.rs"]),
    ] {
        let used: BTreeSet<_> = listed(&read(user), prefix).into_iter().collect();
        assert!(!used.is_empty(), "{user} が何も使っていないように見える");
        for file in files {
            let source = read(file);
            let mut has = declared(&source);
            for (part, names) in &shared {
                if source.contains(&format!("use crate::{part}::*")) {
                    has.extend(names.iter().cloned());
                }
            }
            has.extend(listed(&source, "crate::unix::"));
            let missing: Vec<_> = used.difference(&has).collect();
            assert!(missing.is_empty(), "{file} に無い: {missing:?}");
        }
    }
}
