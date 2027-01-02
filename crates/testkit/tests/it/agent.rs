//! エージェントのサイドバーと、ほかの機能とのつなぎ目。わけは docs/ARCHITECTURE.md の 11 章。
//!
//! 機能は `Editor` のメソッドで呼び合うので、`use` だけを見ても見つからない。定義と呼び出しの両方を読む。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::reading::{code, imports, words};
use crate::sources;

const INSIDE: &str = "editor/src/commands/agent";

/// サイドバーを知っている所と、知っているもの。ここに足すのは、つなぎ目を 1 つ増やすこと。
///
/// `agent` は、クレートかモジュールの名前。`.` で始まるものは、サイドバーが外に見せるメソッド。
const KNOWS: &[(&str, &[&str])] = &[
    ("editor/src/commands/mod.rs", &["agent"]),
    ("editor/src/commands/panels/mod.rs", &["agent"]),
    ("editor/src/commands/preview/mod.rs", &[".is_agent_talk", ".press_agent_talk"]),
    ("editor/src/display/mode_line.rs", &[".agent_choices", ".agent_title"]),
    ("editor/src/event/effect.rs", &["agent"]),
    ("editor/src/event/reply.rs", &["agent"]),
    ("editor/src/event/task.rs", &["agent"]),
    ("editor/src/input/dispatch.rs", &[".keep_agent"]),
    ("host/src/process/agent.rs", &["agent"]),
    ("host/src/worker/preview/mod.rs", &["agent"]),
    ("host/src/worker/tasks.rs", &["agent"]),
    ("settings/src/values.rs", &["agent"]),
    ("testkit/src/errands.rs", &["agent"]),
];

/// サイドバーが使う、ほかの機能のもの。`.` で始まるものは、ほかの機能が `Editor` に足したメソッド。
const USES: &[&str] = &[
    ".chosen",
    ".follow_link",
    ".open_link",
    ".open_panel",
    ".panel_showing",
    "features.panels",
    "history::Sent",
    "panels::panel",
    "preview::looks",
    "prompt::matching",
    "prompt::yes_or_no",
];

/// 1 行にしたもの。長い呼び出しは、点の前で折り返してある。
fn joined(source: &str) -> String {
    code(source).split_whitespace().collect::<Vec<_>>().join(" ").replace(" .", ".")
}

/// `impl Editor` の中で定義して、ほかのファイルに見せるメソッド。
fn methods(source: &str) -> BTreeSet<String> {
    let code = code(source);
    let blocks = code.split("\nimpl Editor {").skip(1).filter_map(|rest| rest.split("\n}").next());
    let lines = blocks.flat_map(str::lines).filter(|line| line.trim_start().starts_with("pub"));
    lines
        .filter_map(|line| line.split_once("fn "))
        .filter_map(|(_, rest)| words(rest).next())
        .map(str::to_owned)
        .collect()
}

fn calls(joined: &str, method: &str) -> bool {
    [".", "Editor::", "Self::"].iter().any(|before| {
        joined.match_indices(&format!("{before}{method}")).any(|(at, found)| {
            !joined[at + found.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
        })
    })
}

/// クレートかモジュールの `agent` を、`use` か、その場のパスで名指している。
fn names_agent(source: &str) -> bool {
    let code = code(source);
    let is_path = |(at, _): (usize, &str)| !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
    imports(&code).iter().any(|path| path.split("::").any(|part| part == "agent"))
        || code.match_indices("agent::").any(is_path)
}

/// サイドバーのソースと、そのほかのソース。
fn both() -> [Vec<(PathBuf, String)>; 2] {
    let all =
        sources("src").into_iter().filter(|(path, _)| !["agent", "acp"].iter().any(|c| path.starts_with(c)));
    let (inside, outside) = all.partition(|(path, _)| path.starts_with(INSIDE));
    [inside, outside]
}

#[test]
fn only_listed_places_know_the_agent_sidebar() {
    let [inside, outside] = both();
    let shown = |line: &&str| line.contains("pub(crate) fn") || line.contains("pub(in crate::commands) fn");
    let mut seen = BTreeSet::new();
    for (path, source) in &inside {
        for line in source.lines().filter(shown) {
            let name = line.split_once("fn ").and_then(|(_, rest)| words(rest).next()).expect("a name");
            assert!(
                name.contains("agent"),
                "{}: 外に見せる {name} の名前に `agent` を含める",
                path.display()
            );
            seen.insert(name.to_owned());
        }
    }
    let mut found = BTreeMap::new();
    for (path, source) in &outside {
        let joined = joined(source);
        let is_state = joined.contains("features.agent") && !path.ends_with("commands/mod.rs");
        assert!(!is_state, "{}: サイドバーの状態に直に触る", path.display());
        let called = seen.iter().filter(|name| calls(&joined, name)).map(|name| format!(".{name}"));
        let known: BTreeSet<_> = called.chain(names_agent(source).then(|| "agent".to_owned())).collect();
        if !known.is_empty() {
            found.insert(path.to_string_lossy().replace('\\', "/"), known);
        }
    }
    let listed: BTreeMap<_, BTreeSet<_>> = KNOWS
        .iter()
        .map(|(path, what)| ((*path).to_owned(), what.iter().map(|w| (*w).to_owned()).collect()))
        .collect();
    assert_eq!(found, listed);
}

#[test]
fn the_agent_sidebar_uses_only_what_is_listed() {
    let [inside, outside] = both();
    let features = Path::new("editor/src/commands");
    let others: BTreeSet<_> =
        outside.iter().filter(|(path, _)| path.starts_with(features)).flat_map(|(_, s)| methods(s)).collect();
    let own: BTreeSet<_> = inside.iter().flat_map(|(_, s)| methods(s)).collect();
    let mut found = BTreeSet::new();
    for (path, source) in &inside {
        let (joined, code) = (joined(source), code(source));
        assert!(!names_git(&code), "{}: git を知らない", path.display());
        found.extend(
            others.difference(&own).filter(|name| calls(&joined, name)).map(|name| format!(".{name}")),
        );
        for path in imports(&code) {
            let Some(rest) = path.strip_prefix("crate::commands::") else { continue };
            // `NONE` などの、命令の性質を表す定数は除く
            if rest.contains("::") {
                let parts: Vec<_> = rest.split("::").take(2).collect();
                found.insert(parts.join("::"));
            }
        }
        for (at, _) in joined.match_indices("features.") {
            let field = words(&joined[at + "features.".len()..]).next().expect("a field");
            if field != "agent" {
                found.insert(format!("features.{field}"));
            }
        }
    }
    assert_eq!(found, USES.iter().map(|name| (*name).to_owned()).collect());
}

fn names_git(code: &str) -> bool {
    imports(code).iter().any(|path| path.split("::").any(|part| part == "git")) || code.contains("git::")
}

/// 読み方そのものの試験。見落とすと、上の 2 つは何も守らない。
#[test]
fn every_way_to_reach_the_sidebar_is_seen() {
    for source in [
        "use agent::Talk;\n",
        "use crate::commands::{diff, agent};\n",
        "use crate::commands::agent::PANEL;\n",
        "fn f() { ::agent::visible(x) }\n",
    ] {
        assert!(names_agent(source), "{source}");
    }
    for source in ["use crate::shell::agents;\n", "fn f() { my_agent::g() }\n", "// agent::Talk\n"] {
        assert!(!names_agent(source), "{source}");
    }
    assert!(calls(&joined("self\n    .keep_agent()"), "keep_agent"));
    assert!(calls(&joined(".subject(Editor::keep_agent)"), "keep_agent"));
    assert!(!calls(&joined("self.keep_agents()"), "keep_agent"));
    let source = "\nimpl Editor {\n    pub(crate) fn a(&self) {}\n    fn b() {}\n}\n\nimpl Other {\n    pub fn c() {}\n}\n";
    assert_eq!(methods(source), BTreeSet::from(["a".to_owned()]));
}
