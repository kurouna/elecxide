//! 元: elecxzy の `*.monkey.test.ts`。標準のキーを無作為に打っても壊れない。

use std::sync::Arc;

use agent::{Event, Question, Speaker, ToolChange};
use editor::{
    Block, BlockRow, BufferKind, Edits, Effect, FileList, FileMatches, HostEvent, Input, MatchedLine,
    OpenError, Order, Project, Reply, Request, SearchSummary, Sheet, Side, Task,
};
use proptest::prelude::*;
use settings::Settings;
use shell::{End, Ran};
use testkit::{Harness, root};
use translate::{Report, Translation};

const KEYS: &[&str] = &[
    "M-s o",
    "M-s l",
    "M-h",
    "C-x C-b",
    "M-g n",
    "M-g p",
    "C-'",
    "C-x p f",
    "C-c i",
    "C-c I",
    "C-c C-c",
    "C-c c",
    "C-c b",
    "C-c w",
    "C-c o",
    "C-c u",
    "h",
    "l",
    "c",
    "R",
    "d",
    "s",
    "C-x r m",
    "M-x g r e p Enter",
    "M-n",
    "}",
    "g",
    "n",
    "q",
    "a",
    "あ",
    "(",
    "Space",
    "Enter",
    "Tab",
    "Backspace",
    "Delete",
    "C-d",
    "C-k",
    "C-w",
    "C-y",
    "M-y",
    "M-d",
    "C-f",
    "C-b",
    "C-n",
    "C-p",
    "C-a",
    "C-e",
    "M-f",
    "M-b",
    "M-<",
    "M->",
    "C-v",
    "M-v",
    "C-l",
    "C-Space",
    "C-u",
    "3",
    "-",
    "C-x",
    "2",
    "o",
    "0",
    "1",
    "C-t",
    "M-t",
    "M-u",
    "M-;",
    "M-^",
    "C-j",
    "C-o",
    "C-/",
    "M-_",
    "C-s",
    "C-r",
    "C-g",
    "M-x",
    "M-z",
    "C-x r s a",
    "C-x r i a",
    "C-x b",
    "C-x k",
    "C-x (",
    "C-x )",
    "C-x e",
    "M-/",
    "M-%",
    "y",
    "n",
    "!",
    "C-q",
    "Insert",
    "S-ArrowRight",
    "C-x C-x",
    "C-c ArrowLeft",
    "C-c ArrowRight",
    "C-x h",
    "C-c c",
    "C-c b",
    "C-c y",
    "C-c r",
    "s",
    "q",
    "M-w",
    "C-x C-t",
    "C-x C-o",
    "C-c l",
    "Escape",
    "C-x Space",
    "C-x r k",
    "C-x r y",
    "C-x r t",
    "M-q",
    "M-Q",
    "C-x Tab",
    "C-M-\\",
    "C-=",
    "C-- C-=",
    "C-x x i",
    "C-x w o ArrowRight",
    "M-x s h e l l Enter",
    "C-c C-c",
    "M-p",
    "M-n",
    "C-u M-! x Enter",
    "C-u M-| x Enter",
    "C-x * q",
    "C-x * e",
    "C-x * t",
    "C-x * x",
    "C-u C-x * s",
    "M-x t r a n s l a t e - b u f f e r Enter",
    "M-x t r a n s l a t e - r e g i o n - r e p l a c e Enter",
    "M-x s h o u t Enter",
    "M-x r e l o a d - p l u g i n s Enter",
];

/// AI エージェントのように、打っている途中で本文を変える。
fn edit_from_outside(h: &mut Harness, seed: usize) {
    let text = h.editor.buffer().text();
    let at = |n: usize| text.floor(text.len() * (seed % n) / n);
    let (from, to) = (at(3).min(at(5)), at(3).max(at(5)));
    let edits = vec![(0..0, "x\n".to_owned()), (from..to, "語".to_owned())];
    let edits = Edits {
        request: Request(0),
        buffer: h.editor.view().buffer,
        seq: h.editor.buffer().log().seq(),
        edits,
    };
    let _ = h.send(Input::Host(HostEvent::Edits(edits)));
}

/// 裏の仕事が、2 回に分けて見つけたことにする。開いているファイルと、無いファイルと、行き過ぎた位置。
fn answer_tasks(h: &mut Harness) {
    let started = |e: &mut Effect| matches!(e, Effect::Start(..));
    for effect in h.effects.extract_if(.., started).collect::<Vec<_>>() {
        let Effect::Start(request, task) = effect else { continue };
        let replies = match task {
            Task::ListFiles { .. } => ["test.txt", "none"].map(|name| {
                let list = FileList { root: root(), files: vec![name.into()], is_cut: false };
                (Reply::Files(list), name == "none")
            }),
            Task::Stat(_) => [false, true].map(|is_last| (Reply::States(Vec::new()), is_last)),
            Task::Load { .. } => {
                [false, true].map(|is_last| (Reply::Loaded(Err(OpenError::NotFound)), is_last))
            }
            Task::Compare { .. } => [false, true].map(|is_last| (Reply::Compared(None), is_last)),
            Task::CompareFolders { .. } => {
                [false, true].map(|is_last| (Reply::Folders(Err("no".into())), is_last))
            }
            Task::Typeset { .. } => [false, true].map(|is_last| {
                (Reply::Typeset { sheet: Sheet::plain("a\nb").into(), drawings: Arc::default() }, is_last)
            }),
            Task::Create { .. } | Task::Trash(_) | Task::BrowseFile(_) => {
                [false, true].map(|is_last| (Reply::Done(Err("no".into())), is_last))
            }
            Task::Run(_) => {
                let ran = Ran {
                    output: "a\nb".into(),
                    errors: String::new(),
                    end: End::Exited(Some(0)),
                    is_cut: false,
                };
                [false, true].map(|is_last| (Reply::Ran(Ok(ran.clone())), is_last))
            }
            Task::Agent { .. } => {
                let tool = ToolChange { id: "t".into(), ..ToolChange::default() };
                let answer = |id: &str, kind| agent::Answer { id: id.into(), name: "a".into(), kind };
                let answers = vec![
                    answer("y", agent::AnswerKind::AllowOnce),
                    answer("n", agent::AnswerKind::RejectOnce),
                ];
                let question = Question { id: 1, tool, answers };
                let text = "# a\n[b](c)".to_owned();
                let said = Event::Said { who: Speaker::Agent, message: None, text };
                let is_working = h.effects.iter().any(|e| matches!(e, Effect::Tell(_, Order::Agent(_))));
                let events = vec![Event::Ready, said, Event::Asked(question)];
                [(Reply::Agent(events), false), (Reply::Ended(Err("no".into())), is_working)]
            }
            Task::Translator => {
                let job = h.effects.iter().rev().find_map(|e| match e {
                    Effect::Tell(_, Order::Translation(translate::Order::Translate(job, _))) => Some(*job),
                    _ => None,
                });
                let job = job.unwrap_or_default();
                let done = Translation { text: "訳\nb\n".into(), ..Translation::default() };
                let events = [translate::Event::Text("訳".into()), translate::Event::Finished(Ok(done))];
                let reports = events.map(|event| Report { job, event }).into();
                [(Reply::Translation(reports), false), (Reply::Ended(Ok(())), true)]
            }
            Task::Plugin(plugin::Order::Run { input, .. }) => {
                let edit = plugin::Edit { range: Some(0..input.cursor), text: "PLUGIN\n".into() };
                let output = plugin::Output { edits: vec![edit], ..plugin::Output::default() };
                let ran = plugin::Answer::Ran(output.check(&input));
                [false, true].map(|is_last| (Reply::Plugin(ran.clone()), is_last))
            }
            Task::Plugin(_) => {
                let loaded = plugin::Answer::Loaded(Ok(vec![crate::plugins::found("a.wat", &["shout"])]));
                [false, true].map(|is_last| (Reply::Plugin(loaded.clone()), is_last))
            }
            Task::Shell { .. } => [(Reply::Said("a\r\n$ ".into()), false), (Reply::Ended(Ok(())), true)],
            Task::Git { .. } => [false, true].map(|is_last| (Reply::Git(Err("no".into())), is_last)),
            Task::Project { .. } => {
                [false, true].map(|is_last| (Reply::Project(Project::default()), is_last))
            }
            Task::ListDir { .. } => [false, true].map(|is_last| (Reply::Entries(Vec::new()), is_last)),
            Task::Grep(_) => {
                let line = |line, found| MatchedLine {
                    line,
                    text: "日本 x".into(),
                    is_cut: true,
                    found: vec![found],
                };
                let lines = vec![line(1, 1..2), line(99, 0..500)];
                let name = "test.txt".to_owned();
                let file = FileMatches { path: root().join(&name), name, encoding: "utf-8".into(), lines };
                let summary = SearchSummary { matches: 2, files: 1, ..SearchSummary::default() };
                [(Reply::Matches(vec![file]), false), (Reply::Searched(summary), true)]
            }
        };
        for (reply, done) in replies {
            let _ = h.send(Input::Host(HostEvent::Reply { request, reply, done }));
        }
    }
}

proptest! {
    #[test]
    fn random_keys_keep_the_editor_sound(
        keys in prop::collection::vec(0..KEYS.len() + 8, 0..120),
        (line_wrapping, completion_preview, line_numbers) in any::<(bool, bool, bool)>(),
        blocks in prop::collection::vec((0..5usize, any::<bool>()), 0..4),
    ) {
        let mut h = Harness::new("fn main() {\n    let 日本 = \"語\"; // |x\n}\n\n(a [b] c)\r\n");
        let settings = Settings {
            line_wrapping,
            completion_preview,
            line_numbers,
            enable_plugins: true,
            ..Settings::default()
        };
        h.editor.configure(settings);
        let blocks = blocks.into_iter().map(|(line, above)| Block {
            line,
            side: if above { Side::Above } else { Side::Below },
            rows: vec![BlockRow { text: "足した段".into(), ..BlockRow::default() }; 2],
        });
        h.editor.set_blocks(h.window(), "test", blocks.collect());
        for k in keys {
            match KEYS.get(k) {
                Some(key) => _ = h.keys(key),
                None => edit_from_outside(&mut h, k),
            }
            answer_tasks(&mut h);
            let frame = h.frame();
            let active: Vec<_> = frame.windows.iter().filter(|w| w.is_active).collect();
            prop_assert_eq!(active.len(), 1);
            for w in &frame.windows {
                for row in &w.rows {
                    prop_assert!(row.spans.iter().all(|(s, _)| row.text.get(s.clone()).is_some()));
                }
                if let Some(c) = w.cursor {
                    prop_assert!(w.rows[c.row].text.is_char_boundary(c.byte));
                }
            }
        }
        for (_, buffer) in h.editor.buffers() {
            prop_assert_eq!(buffer.text().structure_errors(), Vec::<String>::new());
        }
        // どんな途中からでも抜けられる
        h.keys("C-g C-g C-g");
        prop_assert!(h.editor.prompt().is_none() && !h.editor.is_searching());
        let is_list = match h.editor.buffer().kind {
            BufferKind::Panel => h.editor.buffer().read_only,
            kind => kind == BufferKind::Listing,
        };
        prop_assert!(h.editor.accepts_text() != is_list);
    }
}
