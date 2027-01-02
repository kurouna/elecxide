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
    ("editor/src/display/frame/mod.rs", &[".agent_notice"]),
    ("editor/src/display/mode_line.rs", &[".agent_choices", ".agent_notice", ".agent_title"]),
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
    ".added_folders",
    ".chosen",
    ".compare_with_head",
    ".follow_link",
    ".open_link",
    ".open_panel",
    ".panel_showing",
    ".reseat_panel",
    ".show_repository_of",
    "SELF_INSERT",
    "features.panels",
    "history::Sent",
    "panels::panel",
    "preview::looks",
    "prompt::files_came",
    "prompt::matching",
    "prompt::narrowed",
    "prompt::yes_or_no",
];

/// 機能の状態を束ねる所で、サイドバーの状態に触ってよいメソッド。呼ぶ側は、サイドバーのことだとは知らない。
const BUNDLED: &[&str] = &["files_moved", "unfinished"];

/// つなぎ目の言葉のうち、サイドバーのもの。名指せば、サイドバーを知っている。
const WORDS: &[&str] =
    &["Task::Agent", "Task::AgentPast", "Reply::Agent", "Order::Agent", "Manuscript::Talk"];

/// 1 行にしたもの。長い呼び出しは、点の前で折り返してある。
fn joined(source: &str) -> String {
    code(source).split_whitespace().collect::<Vec<_>>().join(" ").replace(" .", ".")
}

/// ファイルの、`commands` から見たモジュール。`commands/agent/show.rs` は `["commands", "agent", "show"]`。
fn module(path: &Path) -> Vec<String> {
    let parts = path.with_extension("");
    let parts = parts.iter().map(|part| part.to_string_lossy().into_owned());
    parts.skip_while(|part| part != "commands").filter(|part| part != "mod").collect()
}

/// `impl Editor` の中で定義して、ほかの機能から呼べるメソッド。`commands` のすぐ下のモジュールの `pub(super)` は、どの機能からも見える。
fn methods(path: &Path, source: &str) -> BTreeSet<String> {
    let code = code(source).replace("\nimpl crate::editor::Editor {", "\nimpl Editor {");
    let blocks = code.split("\nimpl Editor {").skip(1).filter_map(|rest| rest.split("\n}").next());
    let is_near = module(path).len() == 2;
    let is_shown =
        |line: &&str| line.trim_start().starts_with("pub") && (is_near || !line.contains("pub(super)"));
    let lines = blocks.flat_map(str::lines).filter(is_shown);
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
    imports(&code).iter().any(|path| parts(path).any(|part| part == "agent"))
        || code.match_indices("agent::").any(is_path)
        || WORDS.iter().any(|word| {
            let is_whole =
                |(at, _): (usize, &str)| !code[at + word.len()..].starts_with(char::is_alphanumeric);
            code.match_indices(word).any(is_whole)
        })
}

/// パスの部分。別名を付けても、元の名前で見る。
fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.split(" as ").next().unwrap_or_default().split("::").map(str::trim)
}

/// `super` を、ファイルの場所から `crate` で始まる形に直す。
fn absolute(path: &str, at: &Path) -> String {
    let (mut module, mut rest) = (module(at), path);
    while let Some(after) = rest.strip_prefix("super::") {
        (_, rest) = (module.pop(), after);
    }
    if rest == path { path.to_owned() } else { format!("crate::{}::{rest}", module.join("::")) }
}

const TRAITS: &[&str] = &["NONE", "INTERNAL", "LAYOUT", "WINDOWS", "TEXT"];

/// 文字で呼んでいるコマンド。
fn commands_named(joined: &str) -> impl Iterator<Item = String> {
    let calls = ["run_named(", ".call("].into_iter().flat_map(|call| joined.split(call).skip(1));
    calls.filter_map(|rest| Some(format!("\"{}\"", rest.trim_start().strip_prefix('"')?.split('"').next()?)))
}

/// `impl Features` の中で、サイドバーの状態に触るメソッド。
fn bundled(source: &str) -> BTreeSet<String> {
    let code = code(source);
    let blocks = code.split("\nimpl Features {").skip(1).filter_map(|rest| rest.split("\n}").next());
    let methods = blocks.flat_map(|block| block.split("fn ").skip(1));
    let touches = methods.filter(|body| joined(body).contains("self.agent"));
    touches.filter_map(|body| words(body).next()).map(str::to_owned).collect()
}

/// 本文にあるものも含めて、ほかの機能を名指しているもの。`NONE` などの、命令の性質を表す定数 (`TRAITS`) は除く。
fn features_named(at: &Path, source: &str) -> BTreeSet<String> {
    let code = code(source);
    let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == ':';
    let direct = code
        .split(|c| !is_part(c))
        .filter(|path| path.contains("::") && !path.ends_with("::"))
        .map(str::to_owned);
    let all = imports(&code).into_iter().chain(direct);
    let named = all.filter_map(|path| {
        let path = absolute(&path, at);
        let inside = path.strip_prefix("crate::commands::")?;
        let parts: Vec<_> = parts(inside).filter(|part| !part.is_empty()).take(2).collect();
        let is_constant = parts.len() == 1 && TRAITS.contains(&parts[0]);
        (!parts.is_empty() && parts[0] != "agent" && !is_constant).then(|| parts.join("::"))
    });
    named.collect()
}

/// サイドバーのコマンドか、キーの層の名前。
fn names_command(source: &str) -> bool {
    let code = code(source);
    ["\"agent-", "-agent-sidebar\""].iter().any(|name| code.contains(name))
}

/// 数えられない書き方。状態の束をまとめて借りる、機能をまとめて持ち込む。
fn hides_what_it_uses(source: &str) -> bool {
    let (joined, code) = (joined(source), code(source));
    let is_whole = |(at, found): (usize, &str)| !joined[at + found.len()..].starts_with(['.', '(', ':']);
    joined.match_indices("self.features").chain(joined.match_indices("editor.features")).any(is_whole)
        || imports(&code)
            .iter()
            .any(|path| path.ends_with("commands::*") || *path == "crate::commands" || path == "super::*")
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
    let mut seen = BTreeSet::new();
    for (path, source) in &inside {
        for name in methods(path, source) {
            assert!(
                name.contains("agent"),
                "{}: 外に見せる {name} の名前に `agent` を含める",
                path.display()
            );
            seen.insert(name);
        }
    }
    let mut found = BTreeMap::new();
    for (path, source) in &outside {
        let joined = joined(source);
        let is_state = joined.contains("features.agent") && !path.ends_with("commands/mod.rs");
        assert!(!is_state, "{}: サイドバーの状態に直に触る", path.display());
        if path.ends_with("commands/mod.rs") {
            assert_eq!(bundled(source), BUNDLED.iter().map(|name| (*name).to_owned()).collect());
        }
        // 設定の名前だけは、表に並ぶ
        let is_named = names_command(source) && !path.ends_with("settings/src/table.rs");
        assert!(!is_named, "{}: サイドバーのコマンドを、文字で呼んでいる", path.display());
        let is_editor = path.starts_with("editor/src");
        assert!(
            !is_editor || !hides_what_it_uses(source),
            "{}: 何を使うかが、読んで分からない",
            path.display()
        );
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
    let others: BTreeSet<_> = outside
        .iter()
        .filter(|(path, _)| path.starts_with(features))
        .flat_map(|(p, s)| methods(p, s))
        .collect();
    let own: BTreeSet<_> = inside.iter().flat_map(|(p, s)| methods(p, s)).collect();
    let mut found = BTreeSet::new();
    for (path, source) in &inside {
        let (joined, code) = (joined(source), code(source));
        assert!(!names_git(&code), "{}: git を知らない", path.display());
        found.extend(
            others.difference(&own).filter(|name| calls(&joined, name)).map(|name| format!(".{name}")),
        );
        found.extend(features_named(path, source));
        found.extend(commands_named(&joined));
        for (at, _) in joined.match_indices("features.") {
            let field = words(&joined[at + "features.".len()..]).next().expect("a field");
            if !["agent", "agent_past"].contains(&field) {
                found.insert(format!("features.{field}"));
            }
        }
    }
    assert_eq!(found, USES.iter().map(|name| (*name).to_owned()).collect());
}

fn names_git(code: &str) -> bool {
    imports(code).iter().any(|path| parts(path).any(|part| part == "git")) || code.contains("git::")
}

/// 読み方そのものの試験。見落とすと、上の 2 つは何も守らない。
#[test]
fn every_way_to_reach_the_sidebar_is_seen() {
    for source in [
        "use agent::Talk;\n",
        "use crate::commands::{diff, agent};\n",
        "use crate::commands::agent::PANEL;\n",
        "fn f() { ::agent::visible(x) }\n",
        "use crate::commands::agent as side;\n",
        "use super::{agent as side};\n",
        "fn f() { matches!(task, Task::Agent { .. }) }\n",
        "fn f() { Reply::Agent(x) }\n",
    ] {
        assert!(names_agent(source), "{source}");
    }
    for source in ["use crate::shell::agents;\n", "fn f() { my_agent::g() }\n", "// agent::Talk\n"] {
        assert!(!names_agent(source), "{source}");
    }
    assert!(calls(&joined("self\n    .keep_agent()"), "keep_agent"));
    assert!(calls(&joined(".subject(Editor::keep_agent)"), "keep_agent"));
    assert!(!calls(&joined("self.keep_agents()"), "keep_agent"));
    let [top, inner] = ["mod.rs", "show.rs"].map(|name| Path::new(INSIDE).join(name));
    for (at, source) in [
        (&inner, "use crate::commands::files;\n"),
        (&inner, "fn f() { crate::commands::files::file::x() }\n"),
        (&inner, "use super::super::files::file;\n"),
        (&inner, "fn f() { super::super::files::file::x() }\n"),
        (&top, "use super::files::file;\n"),
    ] {
        assert!(features_named(at, source).iter().any(|name| name.starts_with("files")), "{source}");
    }
    for source in ["use crate::commands::{NONE, LAYOUT};\n", "use super::{PANEL, launch::Launch};\n"] {
        assert!(features_named(&inner, source).is_empty(), "{source}");
    }
    for source in [
        "fn f() { let all = &mut self.features; }\n",
        "fn f() { let Features { agent, .. } = &mut self.features; }\n",
        "use crate::commands::*;\n",
        "use crate::commands;\n",
    ] {
        assert!(hides_what_it_uses(source), "{source}");
    }
    for source in [
        "fn f() { self.run_named(\"agent-send\") }\n",
        "fn f() { c.call(\"toggle-agent-sidebar\") }\n",
        "fn f() { layer == \"agent-talk\" }\n",
    ] {
        assert!(names_command(source), "{source}");
    }
    let named: Vec<_> =
        commands_named(&joined("fn f() { e.run_named(\n \"git-stage-all\", x) }\n")).collect();
    assert_eq!(named, ["\"git-stage-all\""]);
    let hub = "\nimpl Features {\n    pub fn a(&self) { self\n        .agent.x() }\n    fn b(&self) { self.tree.x() }\n}\n";
    assert_eq!(bundled(hub), BTreeSet::from(["a".to_owned()]));
    assert!(!hides_what_it_uses("fn f() { self.features\n    .panels.x() }\n"));
    for (source, found) in [
        ("\nimpl crate::editor::Editor {\n    pub const fn a(&self) {}\n    pub(super) fn d() {}\n}\n", "a"),
        (
            "\nimpl Editor {\n    pub(crate) fn a(&self) {}\n    fn b() {}\n}\n\nimpl Other {\n    pub fn c() {}\n}\n",
            "a",
        ),
    ] {
        assert_eq!(methods(&inner, source), BTreeSet::from([found.to_owned()]));
    }
    let near = "\nimpl Editor {\n    pub(super) fn a(&self) {}\n}\n";
    assert!(methods(&inner, near).is_empty());
    for path in ["editor/src/commands/font.rs", "editor/src/commands/files/mod.rs"] {
        assert_eq!(methods(Path::new(path), near).len(), 1, "{path}");
    }
}
