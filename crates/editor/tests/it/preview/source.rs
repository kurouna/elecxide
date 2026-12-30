//! 元の本文が閉じられたり、名前や場所を変えたりしたとき。

use std::collections::{BTreeMap, BTreeSet};

use constants::preview::MAX_BYTES;
use editor::{Effect, Input, Request, Task};
use proptest::prelude::*;
use testkit::{Harness, read_markdown, root};

use super::{open, resize};

fn asked(h: &Harness) -> Vec<Request> {
    let request = |e: &Effect| match e {
        Effect::Start(request, Task::Typeset { .. }) => Some(*request),
        _ => None,
    };
    h.held.iter().filter_map(request).collect()
}

fn is_cancelled(h: &Harness, request: Request) -> bool {
    h.effects.iter().any(|e| matches!(e, Effect::Cancel(gone) if *gone == request))
}

fn held(source: &str) -> Harness {
    let mut h = Harness::default();
    resize(&mut h, 60, 20);
    open(&mut h, "docs/a.md", source);
    h.hold = true;
    h.keys("C-c v");
    h
}

/// 時間の掛かる図を描いているかもしれない。
#[test]
fn work_stops_with_either_buffer() {
    for name in ["a.md", "*Markdown Preview: a.md*"] {
        let mut h = held("text\n");
        let [request] = asked(&h)[..] else { panic!("{:?}", h.held) };
        h.keys("C-x k C-a C-k").type_text(name).keys("Enter");
        assert!(is_cancelled(&h, request), "{name}");
    }
}

/// 元が無くなっても、プレビューはプレビュー。
#[test]
fn a_preview_without_its_source_is_not_previewed() {
    for is_read in [true, false] {
        let mut h = held("text\n");
        h.keys("C-x b Enter");
        h.hold = !is_read;
        if is_read {
            h.reply();
        }
        h.keys("C-x b C-a C-k").type_text("*Markdown Preview: a.md*").keys("Enter");
        h.keys("C-x k C-a C-k").type_text("a.md").keys("Enter");
        for command in ["preview-markdown", "preview-text"] {
            h.command(command);
            assert_eq!(h.message(), "This is a preview already", "{is_read}");
        }
        h.keys("C-c v");
        assert_eq!(h.message(), "The source is closed");
    }
}

/// 図を描いている間に大きくなったら、描き終えても、古いものは見せない。
#[test]
fn a_source_that_grew_too_large_stops_the_work() {
    let mut h = Harness::default();
    resize(&mut h, 60, 20);
    open(&mut h, "a.md", "```box\n5x5\n```\n");
    h.hold = true;
    h.keys("C-x 2 C-c v C-x o");
    let [request] = asked(&h)[..] else { panic!("{:?}", h.held) };
    let drawings = std::sync::Arc::default();
    let first =
        editor::Reply::Typeset { sheet: Box::new(editor::Sheet::plain("first".to_owned())), drawings };
    h.answer_to(request, first, false);
    let _ = h.send(Input::Text("x".repeat(MAX_BYTES + 1)));
    assert!(is_cancelled(&h, request));
    assert_eq!(h.message(), "Too large to preview");
}

/// 並べる仕事が落ちたら、訳を見せる。本文が変わるまで、頼み直さない。
#[test]
fn a_preview_that_falls_over_is_not_asked_again() {
    let mut h = Harness::default();
    resize(&mut h, 60, 20);
    open(&mut h, "a.md", "one\n");
    h.hold = true;
    h.keys("C-x 2 C-c v");
    let Some(Effect::Start(request, task)) = h.held.pop() else { panic!("not asked") };
    h.answer_to(request, task.broken("it fell".into()), true);
    assert!(h.held.is_empty(), "{:?}", h.held);
    assert_eq!(h.text(), "it fell");
    h.keys("C-x o").type_text("x");
    assert_eq!(h.held.len(), 1);
    h.reply();
    h.keys("C-x o");
    assert_eq!(h.text(), "xone");
}

#[test]
fn a_renamed_source_is_followed() {
    let mut h = Harness::default();
    resize(&mut h, 60, 20);
    h.write("docs/b.md", "old place");
    h.write("new/b.md", "new place");
    open(&mut h, "docs/a.md", "[link](b.md)\n");
    h.keys("C-x 2 C-c v C-x o C-x C-w C-a C-k");
    h.type_text(&root().join("new").join("c.md").display().to_string()).keys("Enter C-x o");
    assert_eq!(h.editor.buffer().name, "*Markdown Preview: c.md*");
    h.keys("Enter");
    assert_eq!(h.text(), "new place");
}

const STEPS: [&str; 12] = [
    "C-c v",
    "C-x 3",
    "C-x o",
    "C-x 1",
    "C-x b Enter",
    "C-x k Enter y",
    "x",
    "Enter",
    "C-/",
    "C-x C-w C-a C-k n e w . m d Enter y",
    "reply",
    "elapse",
];

proptest! {
    /// どの順に閉じ、名前を変え、返事が遅れても、要らない仕事は残らず、最後に見せるものは今の本文になる。
    #[test]
    fn previews_settle_whatever_happens(steps in prop::collection::vec(prop::sample::select(&STEPS[..]), 0..25)) {
        let mut h = Harness::default();
        resize(&mut h, 80, 20);
        open(&mut h, "docs/a.md", "# a\n\ntext\n");
        h.hold = true;
        // プレビューと、その元。元を閉じた後に、別のバッファが同じ名前になることがあるので、出たときの番号で覚える
        let mut sources = BTreeMap::new();
        for step in &steps {
            match *step {
                "reply" => h.reply_once(),
                "elapse" => h.elapse(),
                keys => _ = h.keys(keys),
            }
            let gone: BTreeSet<_> =
                h.effects.iter().filter_map(|e| if let Effect::Cancel(r) = e { Some(*r) } else { None }).collect();
            let running = asked(&h).into_iter().filter(|request| !gone.contains(request)).count();
            let buffers: BTreeMap<_, _> = h.editor.buffers().map(|(id, b)| (id, b.name.clone())).collect();
            for (id, name) in &buffers {
                // 同じ名前が 2 つあれば、終わりに `<2>` が付く
                let Some((source, _)) = name.split_once("Preview: ").and_then(|(_, n)| n.rsplit_once('*')) else { continue };
                let named = buffers.iter().find(|(_, name)| *name == source).map(|(id, _)| *id);
                sources.entry(*id).or_insert(named);
            }
            let live = sources.iter().filter(|(id, _)| buffers.contains_key(id)).filter_map(|(_, source)| *source);
            let live = live.filter(|source| buffers.contains_key(source)).count();
            prop_assert!(running <= live, "{running} {buffers:?}");
        }
        h.reply();
        h.elapse();
        for w in &h.frame().windows {
            // 元が閉じられていれば、最後に見せたもののまま。名前を付けて保存したものは、もうプレビューではない
            let source = sources.get(&w.buffer).copied().flatten().and_then(|id| h.editor.buffer_of(id));
            let shown = h.editor.buffer_of(w.buffer).filter(|b| b.name.contains("Preview: "));
            if let (Some(source), Some(shown)) = (source, shown) {
                let source = source.text().to_string();
                let is_markdown = shown.name.starts_with("*Markdown");
                let expected = if is_markdown { read_markdown(&source) } else { source };
                prop_assert_eq!(shown.text().to_string(), expected, "{:?}", &steps);
            }
        }
    }
}
