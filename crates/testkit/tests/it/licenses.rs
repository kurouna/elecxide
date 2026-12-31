//! 配る物に入るクレートの権利の表記。`LICENSES-THIRD-PARTY.txt` はここで作り、依存とずれたら落ちる。
//!
//! 作り直す: `$env:UPDATE_LICENSES = 1; cargo test -p testkit licenses`

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const LISTING: &str = "LICENSES-THIRD-PARTY.txt";
/// 表記を集める OS。どれかで使うものは、すべて載せる。
const TARGETS: &[&str] = &[
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
];

/// 使ってよいライセンス。ここに無いものしか選べないクレートが入ったら、MIT のまま配れるかを確かめてから足す。
/// MPL-2.0 は、書き換えずに使い、ソースのある所を示せばよい。
const ALLOWED: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "Apache-2.0 WITH LLVM-exception",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "ISC",
    "MPL-2.0",
    "Unicode-3.0",
    "Zlib",
];

const HEADER: &str = "\
Third-party software and materials in elecxide

elecxide itself is under the MIT License (see LICENSE). It contains the software listed below, each under
its own license. Where a choice is offered, any of the licenses may be chosen. Keep this file and LICENSE
together with the program when you pass it on.

The list covers Windows, macOS and Linux; a program for one of them contains a part of it.
The unmodified source of every crate is at https://crates.io/crates/<name>/<version>.

This file is generated. See crates/testkit/tests/it/licenses.rs.
";

struct Package {
    name: String,
    version: String,
    license: String,
    /// 元のリポジトリの名前。
    repository: String,
    folder: PathBuf,
}

pub(crate) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 改行と行末の空白の違いをならす。同じ文面を 1 度だけ載せるため。
fn read(path: &Path) -> String {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<_> = text.trim_start_matches('\u{feff}').lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

/// `app` に組み込まれる、よそのクレート。試験とビルドのときだけ使うものは入らない。
fn shipped() -> Vec<Package> {
    let mut found: Vec<_> = TARGETS.iter().flat_map(|target| linked(target)).collect();
    found.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    found.dedup_by(|a, b| a.folder == b.folder);
    found
}

/// 1 度に 1 つの OS だけを聞く。`--filter-platform` を並べると cargo 1.100 が落ちる。
fn linked(target: &str) -> Vec<Package> {
    let mut cargo = Command::new(env!("CARGO"));
    cargo.current_dir(root()).args([
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--filter-platform",
        target,
    ]);
    let output = cargo.output().expect("cargo metadata");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let all: Value = serde_json::from_slice(&output.stdout).expect("json");
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let by_id = |value: &Value| {
        list(value).into_iter().map(|item| (word(&item["id"]), item)).collect::<BTreeMap<_, _>>()
    };
    let (packages, nodes) = (by_id(&all["packages"]), by_id(&all["resolve"]["nodes"]));
    let app = packages.iter().find(|(_, p)| p["name"] == "app" && p["source"].is_null()).expect("app").0;
    let (mut seen, mut next) = (BTreeSet::new(), vec![app.clone()]);
    while let Some(id) = next.pop() {
        if seen.insert(id.clone()) {
            let deps = list(&nodes[&id]["deps"]).into_iter();
            let linked = deps.filter(|d| list(&d["dep_kinds"]).iter().any(|k| k["kind"].is_null()));
            next.extend(linked.map(|d| word(&d["pkg"])));
        }
    }
    let foreign = seen.iter().map(|id| &packages[id]).filter(|p| !p["source"].is_null());
    let package = |p: &Value| Package {
        name: word(&p["name"]),
        version: word(&p["version"]),
        license: word(&p["license"]),
        repository: word(&p["repository"])
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned(),
        folder: Path::new(&word(&p["manifest_path"])).parent().expect("folder").to_owned(),
    };
    foreign.map(package).collect()
}

/// 許すものだけを選んで、`license` を満たせるか。`MIT/Apache-2.0` の古い書き方も読む。
fn is_allowed(license: &str) -> bool {
    /// 括弧の外にある `word` で切る。
    fn split<'a>(expression: &'a str, word: &str) -> Vec<&'a str> {
        let (mut parts, mut depth, mut start) = (Vec::new(), 0, 0);
        for (at, c) in expression.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if depth == 0 && at >= start && expression[at..].starts_with(word) => {
                    parts.push(&expression[start..at]);
                    start = at + word.len();
                }
                _ => {}
            }
        }
        parts.push(&expression[start..]);
        parts
    }
    fn holds(expression: &str) -> bool {
        let expression = expression.trim();
        if let [_, _, ..] = split(expression, " OR ")[..] {
            return split(expression, " OR ").into_iter().any(holds);
        }
        if let [_, _, ..] = split(expression, " AND ")[..] {
            return split(expression, " AND ").into_iter().all(holds);
        }
        match expression.strip_prefix('(').and_then(|e| e.strip_suffix(')')) {
            Some(inner) => holds(inner),
            None => ALLOWED.contains(&expression),
        }
    }
    holds(&license.replace('/', " OR "))
}

/// パッケージに入っている、権利の表記のファイル。
fn notices(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut next = vec![folder.to_owned()];
    while let Some(dir) = next.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().to_lowercase());
            if path.is_dir() {
                // 組み込まれないもの
                let is_apart = ["test", "example", "bench", "doc"].iter().any(|w| name.contains(w));
                next.extend((!is_apart).then_some(path));
            } else if is_notice(&name) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn is_notice(name: &str) -> bool {
    let is_named = ["license", "licence", "copying", "copyright", "notice", "unlicense", "patents"]
        .iter()
        .any(|word| name.starts_with(word));
    let is_source = [".rs", ".c", ".h", ".html"].iter().any(|end| name.ends_with(end));
    is_named && !is_source
}

/// パッケージの表記と、パッケージに入れ忘れられた NOTICE (`assets/licenses/notices`)。Apache-2.0 では、どちらも添える決まり。
fn texts(package: &Package) -> Vec<String> {
    let forgotten = root().join("assets/licenses/notices").join(format!("{}.txt", package.name));
    licenses(package).into_iter().chain(forgotten.is_file().then(|| read(&forgotten))).collect()
}

/// パッケージに表記が無ければ、元のリポジトリから `assets/licenses` に写したもので補う。
fn licenses(package: &Package) -> Vec<String> {
    let found = notices(&package.folder);
    if !found.is_empty() {
        return found.iter().map(|path| read(path)).filter(|text| !text.is_empty()).collect();
    }
    let kept = root().join("assets/licenses");
    let own = kept.join("repositories").join(format!("{}.txt", package.repository));
    if own.is_file() {
        return vec![read(&own)];
    }
    assert!(
        package.license.contains("Apache-2.0"),
        "{} {} ({}) には表記のファイルが無い。元のリポジトリで確かめ、{} に置く",
        package.name,
        package.version,
        package.license,
        own.display()
    );
    let exception = package.license.contains("LLVM-exception").then_some("LLVM-exception.txt");
    ["Apache-2.0.txt"].into_iter().chain(exception).map(|name| read(&kept.join(name))).collect()
}

fn listing(packages: &[Package]) -> String {
    let rule = "=".repeat(80);
    let mut out = format!("{HEADER}\n{rule}\nCrates\n{rule}\n\n");
    let mut users: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut order = Vec::new();
    for package in packages {
        let title = format!("{} {}", package.name, package.version);
        out += &format!("{title}  ({})\n", package.license);
        for text in texts(package) {
            let named = users.entry(text.clone()).or_default();
            if named.is_empty() {
                order.push(text);
            }
            if !named.contains(&title) {
                named.push(title.clone());
            }
        }
    }
    for text in order {
        out += &format!("\n{rule}\n{}\n{rule}\n\n{text}\n", users[&text].join("\n"));
    }
    let mut parts: Vec<_> = fs::read_dir(root().join("assets/licenses/parts"))
        .expect("parts")
        .flatten()
        .map(|e| e.path())
        .collect();
    parts.sort();
    parts.push(root().join("assets/themes/LICENSES.txt"));
    parts.extend(font_licenses());
    for part in parts {
        out += &format!("\n{rule}\n{}\n", read(&part));
    }
    out
}

#[test]
fn every_shipped_crate_may_be_used_and_is_listed() {
    let packages = shipped();
    assert!(packages.len() > 300, "依存が読めていない: {}", packages.len());
    let refused: Vec<_> = packages.iter().filter(|p| !is_allowed(&p.license)).collect();
    let refused: Vec<_> = refused.iter().map(|p| format!("{} ({})", p.name, p.license)).collect();
    assert!(refused.is_empty(), "MIT のまま配れるか確かめる: {refused:?}");
    let (path, expected) = (root().join(LISTING), listing(&packages));
    if std::env::var_os("UPDATE_LICENSES").is_some() {
        fs::write(&path, &expected).expect("write");
    }
    let kept = fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(
        kept == expected,
        "{LISTING} が依存とずれている。UPDATE_LICENSES=1 を付けて `cargo test -p testkit licenses` で作り直す"
    );
}

/// `assets/fonts` の書体ごとの文面。書体を足したら、ここに無いだけで落ちる。
fn font_licenses() -> Vec<PathBuf> {
    let folders = fs::read_dir(root().join("assets/fonts")).expect("fonts").flatten();
    let mut found: Vec<_> = folders.map(|folder| folder.path().join("OFL.txt")).collect();
    found.sort();
    found
}

#[test]
fn forgotten_notices_are_listed() {
    let (packages, kept) = (shipped(), fs::read_to_string(root().join(LISTING)).expect("listing"));
    let kept = kept.replace("\r\n", "\n");
    let notices = fs::read_dir(root().join("assets/licenses/notices")).expect("notices");
    for path in notices.flatten().map(|entry| entry.path()) {
        let name = path.file_stem().expect("name").to_string_lossy();
        assert!(packages.iter().any(|p| p.name == name), "{name} はもう入っていない");
        assert!(kept.contains(&read(&path)), "{name}");
    }
}

#[test]
fn choices_of_licenses_are_read() {
    for good in [
        "MIT",
        "MIT/Apache-2.0",
        "GPL-3.0 OR MIT",
        "(MIT OR GPL-2.0) AND Unicode-3.0",
        "Apache-2.0 / MIT",
        // `AND` が先に結び付く
        "MIT OR GPL-3.0 AND BSD-3-Clause",
        "GPL-3.0 AND BSD-3-Clause OR MIT",
    ] {
        assert!(is_allowed(good), "{good}");
    }
    for bad in [
        "GPL-3.0-or-later",
        "MIT AND GPL-3.0",
        "(MIT OR ISC) AND LGPL-3.0",
        "",
        "Apache-2.0 WITH Other",
        "GPL-3.0 OR MIT AND LGPL-3.0",
        "MIT AND (GPL-3.0 OR LGPL-3.0)",
    ] {
        assert!(!is_allowed(bad), "{bad}");
    }
}
