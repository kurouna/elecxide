//! 本文に働くコマンドのすべてに、同じ約束を確かめる。足したコマンドも、ここで必ず見る。
//!
//! 元: elecxzy `keybinds/{commandHelpers,prefixArg,commands.integration}.test.ts` などに散らばっていた約束

use std::collections::BTreeSet;
use std::sync::Mutex;

use editor::Prefix;
use testkit::Harness;

/// ファイル名と本文。`¦` はマーク、`|` はカーソル。
const TEXTS: &[(&str, &str)] = &[
    ("a.txt", "|"),
    ("a.rs", "¦|a"),
    ("a.rs", "|(a b) c\n"),
    ("a.txt", "a b|\n\n\nc d"),
    ("a.txt", "¦b a\n漢字 か\u{3099} 👨‍👩‍👧|\nc"),
    ("a.md", "  (|)\n\t¦x 12 3\n|- [ ] y"),
    ("a.py", "a\n¦  b  \nb\na|"),
];

const PREFIXES: &[Option<Prefix>] = &[
    None,
    Some(Prefix::Universal(4)),
    Some(Prefix::Universal(-1)),
    Some(Prefix::Number(0)),
    Some(Prefix::Number(1)),
    Some(Prefix::Number(3)),
    Some(Prefix::Number(-2)),
];

/// 手分けする数。
const WORKERS: usize = 6;

/// 取り消しそのものと、次に打つ文字を本文に入れるもの。
const UNDOES: &[&str] = &["quoted-insert", "undo", "redo", "undo-tree-apply", "playback-history"];

/// 尋ねられたら答える。文字は問いごとに替え、受けてもらえなければ数にする。
fn run(h: &mut Harness, command: &str, prefix: Option<Prefix>) {
    h.editor.execute(command, prefix, Vec::new(), &mut h.host);
    h.settle();
    let label = |h: &Harness| h.editor.prompt().map(|(label, _)| label.to_owned());
    for word in ["a", "b", "a", "b"] {
        let Some(asked) = label(h) else { break };
        if asked.ends_with("(y or n) ") {
            h.keys("y");
            continue;
        }
        // 1 文字で答える問いは、もう閉じている
        if h.type_text(word).editor.prompt().is_some() {
            h.keys("Enter");
        }
        if label(h).as_ref() == Some(&asked) {
            h.keys("C-a C-k").type_text("3").keys("Enter");
        }
    }
    h.keys("C-g");
}

/// 文字を打つもの。続けて打った文字と、1 つの編集になる。
const TYPES: &[&str] = &["agent-type-at-sign", "agent-type-slash"];

/// 本文とカーソル。別のバッファへ移っていれば `None`。
fn here(h: &Harness, name: &str) -> Option<(String, usize)> {
    (h.editor.buffer().name == name).then(|| (h.text(), h.editor.view().cursor()))
}

/// 見た目の 1 文字の境目か。
fn is_boundary(h: &Harness, at: usize) -> bool {
    let text = h.editor.buffer().text();
    text.prev_grapheme(at).is_none_or(|before| text.next_grapheme(before) == Some(at))
}

fn commands() -> Vec<&'static str> {
    Harness::default().editor.commands().iter().map(|c| c.name).filter(|n| !UNDOES.contains(n)).collect()
}

/// どのコマンドが、どこで、どんな前置引数を受けても、1 回の取り消しで本文もカーソルも元に戻り、やり直せる。
/// 続けて打った文字は、そのコマンドとは別に戻る。
#[test]
fn whatever_a_command_writes_is_undone_at_once() {
    static WRITERS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let wrong = for_each(|command, prefix, (name, text)| {
        let mut h = Harness::default();
        h.open(name, text);
        let before = here(&h, name);
        run(&mut h, command, prefix);
        assert_eq!(h.editor.buffer().text().structure_errors(), Vec::<String>::new(), "{command}");
        let after = here(&h, name)?;
        let view = h.editor.view();
        if let Some(at) =
            [Some(view.cursor()), view.mark()].into_iter().flatten().find(|at| !is_boundary(&h, *at))
        {
            return Some(format!("見た目の 1 文字の途中 ({at}): {after:?}"));
        }
        let same = |h: &Harness| here(h, name).map(|(text, _)| text) == Some(after.0.clone());
        // 編集のまとまりを閉じ忘れると、次に打つ文字とつながる
        if prefix.is_none() && !TYPES.contains(&command) && !h.editor.buffer().read_only {
            h.type_text("z");
            if !same(h.command("undo")) {
                return Some(format!("打った文字と一緒に戻る: {after:?} → {:?}", h.text()));
            }
        }
        if same(&h) && before.as_ref().map(|b| &b.0) == Some(&after.0) {
            return None;
        }
        WRITERS.lock().expect("writers").insert(command.to_owned());
        h.command("undo");
        if here(&h, name) != before {
            return Some(format!("{before:?} → {after:?} → {:?}", here(&h, name)));
        }
        (!same(h.command("redo"))).then(|| format!("やり直し: {after:?} → {:?}", h.text()))
    });
    assert!(wrong.is_empty(), "{}: {:#?}", wrong.len(), &wrong[..wrong.len().min(60)]);
    let writers = WRITERS.lock().expect("writers");
    assert!(writers.len() > 45, "確かめたことになっていない: {writers:?}");
}

/// コマンドと前置引数と、ファイル名と本文から、合わなかったわけを返す。
type Check = fn(&str, Option<Prefix>, (&str, &str)) -> Option<String>;

/// すべての組み合わせで確かめ、合わなかったものを集める。
fn for_each(check: Check) -> Vec<String> {
    let commands = commands();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut wrong = Vec::new();
        while let Some(command) = commands.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            for prefix in PREFIXES {
                let found = TEXTS.iter().filter_map(|text| Some((text, check(command, *prefix, *text)?)));
                wrong.extend(found.map(|(text, why)| format!("{command} {prefix:?} {text:?}: {why}")));
            }
        }
        wrong
    };
    std::thread::scope(|scope| {
        let all: Vec<_> = (0..WORKERS).map(|_| scope.spawn(work)).collect();
        let mut wrong: Vec<_> = all.into_iter().flat_map(|w| w.join().expect("worker")).collect();
        wrong.sort();
        wrong
    })
}

/// 読み取り専用のバッファは、どのコマンドも書き換えない。ほかのバッファへ移るコマンドでも同じ。
#[test]
fn no_command_writes_a_read_only_buffer() {
    let wrong = for_each(|command, prefix, (name, text)| {
        let mut h = Harness::default();
        h.open(name, text);
        let before = h.text();
        h.command("read-only-mode");
        run(&mut h, command, prefix);
        let kept = h.editor.buffers().find(|(_, b)| b.name == name);
        kept.map(|(_, b)| b.text().to_string()).filter(|text| *text != before)
    });
    assert_eq!(wrong, Vec::<String>::new());
}
