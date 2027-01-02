//! 元: elecxzy の `*.monkey.test.ts`。標準のキーを無作為に打っても壊れない。

use std::sync::Arc;

use agent::{Event, Question, Speaker, ToolChange};
use compare::Comparison;
use editor::{
    Action, Block, BlockRow, BufferKind, Edits, Effect, FileList, FileMatches, FileStamp, HostEvent, Input,
    LoadedFile, MatchedLine, OpenError, Order, Preedit, Project, Reply, Request, Revision, SaveError,
    SearchSummary, Sheet, Side, Task,
};
use proptest::prelude::*;
use settings::Settings;
use shell::{End, Ran};
use testkit::{Harness, SIZES, root};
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
    "M-x p l a y b a c k - h i s t o r y Enter",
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
    "C-x r Space b",
    "C-x r w c",
    "C-x r j b",
    "C-x r j c",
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
    "C-x x g y",
    "C-;",
    "C-x M-f",
    "C-x M-w",
    "M-x m o z c - u s e r - d i c t - l i s t Enter",
    "M-x m o z c - u s e r - d i c t - a d d Enter",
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

/// ファイルを選ぶ OS の画面を、`seed` で決めたとおりに閉じる。開いている、無い、選ばない、出せない。
fn answer_dialogs(h: &mut Harness, seed: usize) {
    let asked = |e: &mut Effect| matches!(e, Effect::Choose(..));
    for effect in h.effects.extract_if(.., asked).collect::<Vec<_>>() {
        let Effect::Choose(request, _) = effect else { continue };
        let chosen = match seed % 4 {
            0 => Ok(Some(root().join("test.txt"))),
            1 => Ok(Some(root().join("none"))),
            2 => Ok(None),
            _ => Err("no".into()),
        };
        let _ = h.send(Input::Host(HostEvent::Reply { request, reply: Reply::Chosen(chosen), done: true }));
    }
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
            // 2 つめの返事は、もう古い本文に当てるものになる
            Task::Reload { basis, .. } => {
                let content = Revision::new(basis.clone(), format!("外\n{}y", basis.text)).into();
                let stamp = FileStamp { modified: None, len: 1 };
                let file =
                    LoadedFile { content, encoding: "utf-8".into(), stamp, lossy: false, read_only: false };
                [false, true].map(|is_last| (Reply::Reloaded(Ok(file.clone())), is_last))
            }
            Task::Compare { old, new, options } => {
                let found = Comparison::new(&old, &new, options, &|| false).ok_or("no".to_owned());
                [(Reply::Compared(found), true), (Reply::Compared(Err("no".into())), true)]
            }
            Task::CompareFolders { .. } => {
                [false, true].map(|is_last| (Reply::Folders(Err("no".into())), is_last))
            }
            Task::Typeset { .. } => [false, true].map(|is_last| {
                (Reply::Typeset { sheet: Sheet::plain("a\nb").into(), drawings: Arc::default() }, is_last)
            }),
            Task::Create { .. } | Task::Trash(_) | Task::BrowseFile(_) | Task::Reveal(_) | Task::Print(_) => {
                [false, true].map(|is_last| (Reply::Done(Err("no".into())), is_last))
            }
            Task::ExportPdf { .. } => {
                [false, true].map(|is_last| (Reply::Saved(Err(SaveError::Conflict)), is_last))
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
            Task::AgentPast { dir, .. } => {
                let past = |id: &str| agent::Past {
                    id: id.into(),
                    dir: dir.clone(),
                    title: "t".into(),
                    updated: Some("2027-01-02T03:04:05Z".into()),
                };
                let found = Event::Past { found: vec![past("a"), past("b")], is_cut: false };
                [(Reply::Agent(vec![found]), false), (Reply::Ended(Ok(())), true)]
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
                let ran = plugin::Answer::Ran(output.check(&input, &plugin::Brake::default()));
                [false, true].map(|is_last| (Reply::Plugin(ran.clone()), is_last))
            }
            Task::Plugin(_) => {
                let loaded = plugin::Answer::Loaded(Ok(vec![crate::plugins::found("a.wat", &["shout"])]));
                [false, true].map(|is_last| (Reply::Plugin(loaded.clone()), is_last))
            }
            Task::Shell { .. } => [(Reply::Said("a\r\n$ ".into()), false), (Reply::Ended(Ok(())), true)],
            Task::Git { .. } => [false, true].map(|is_last| (Reply::Git(Err("no".into())), is_last)),
            Task::Lexicon { .. } => {
                let word = lexicon::Word {
                    reading: "あ".into(),
                    word: "亜".into(),
                    part: 1,
                    comment: String::new(),
                };
                let entries = vec![lexicon::Entry { dictionary: "d".into(), word: word.clone() }];
                let done = lexicon::Done::Added { word, is_new: true };
                let answer = Box::new(lexicon::Answer { done, entries });
                [false, true].map(|is_last| (Reply::Lexicon(Ok(answer.clone())), is_last))
            }
            Task::Candidates { .. } => {
                let asked = h.effects.iter().rev().find_map(|e| match e {
                    Effect::Tell(_, Order::Candidates(key)) => Some(key.clone()),
                    _ => None,
                });
                let segment = migemo::Segment { reading: "に".into(), candidates: vec!["日".into()] };
                let found = Reply::Candidates(asked.unwrap_or_default(), vec![segment]);
                [(found, false), (Reply::Ended(Err("no".into())), true)]
            }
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

/// キーのほかに起きること。点と量は 0〜1 で選び、画面の外にも出す。
#[derive(Clone, Debug)]
enum Act {
    Key(usize),
    Click {
        window: usize,
        at: (f32, f32),
        extend: bool,
        clicks: usize,
    },
    Drag {
        window: usize,
        at: (f32, f32),
    },
    Release,
    ClickField(f32),
    Scroll {
        window: usize,
        rows: f64,
    },
    ScrollTo {
        window: usize,
        progress: f64,
    },
    Border {
        border: usize,
        at: f32,
        is_done: bool,
    },
    ResetBorder(usize),
    Tab {
        tab: usize,
        to: Option<usize>,
        closes: bool,
    },
    Resize(f32, f32),
    Elapse,
    Activate(bool),
    Close,
    /// ここから先の保存が、失敗するか。
    FillDisk(bool),
    Outside(usize),
    /// 変換中の文字が、変わるか消える。
    Preedit(bool),
}

/// 選んだものを保存まで進める打ち方。無作為に 1 文字ずつ選んでいては、そこまで届かない。
const SAVES: &[&str] =
    &["C-x C-s", "C-x s", "C-x s !", "C-x C-c", "y", "n", "!", "C-x C-w a Enter", "C-x C-s"];

fn act() -> impl Strategy<Value = Act> {
    let point = || (-0.5f32..1.5, -0.5f32..1.5);
    let window = 0..4usize;
    prop_oneof![
        8 => (0..KEYS.len() + SAVES.len()).prop_map(Act::Key),
        3 => (KEYS.len()..KEYS.len() + SAVES.len()).prop_map(Act::Key),
        4 => (window.clone(), point(), any::<bool>(), 1..4usize)
            .prop_map(|(window, at, extend, clicks)| Act::Click { window, at, extend, clicks }),
        6 => (window.clone(), point()).prop_map(|(window, at)| Act::Drag { window, at }),
        1 => Just(Act::Release),
        2 => (-0.5f32..1.5).prop_map(Act::ClickField),
        2 => (window.clone(), -40f64..40.).prop_map(|(window, rows)| Act::Scroll { window, rows }),
        1 => (window, -0.5..1.5).prop_map(|(window, progress)| Act::ScrollTo { window, progress }),
        2 => (0..3usize, -0.5f32..1.5, any::<bool>())
            .prop_map(|(border, at, is_done)| Act::Border { border, at, is_done }),
        1 => (0..3usize).prop_map(Act::ResetBorder),
        2 => (0..4usize, prop::option::of(0..5usize), any::<bool>())
            .prop_map(|(tab, to, closes)| Act::Tab { tab, to, closes }),
        1 => (1f32..200., 1f32..60.).prop_map(|(width, height)| Act::Resize(width, height)),
        3 => Just(Act::Elapse),
        1 => any::<bool>().prop_map(Act::Activate),
        2 => Just(Act::Close),
        1 => any::<bool>().prop_map(Act::FillDisk),
        1 => (0..8usize).prop_map(Act::Outside),
        2 => any::<bool>().prop_map(Act::Preedit),
    ]
}

fn perform(h: &mut Harness, act: &Act) {
    let frame = h.frame();
    let pane = |n: usize| &frame.windows[n % frame.windows.len()];
    let within = |n: usize, (x, y): (f32, f32)| {
        let body = pane(n).body;
        (body.x + body.width * x, body.y + body.height * y)
    };
    let border = |n: usize| (!frame.borders.is_empty()).then(|| &frame.borders[n % frame.borders.len()]);
    let input = match *act {
        Act::Key(n) => {
            h.keys(KEYS.get(n).unwrap_or_else(|| &SAVES[n - KEYS.len()]));
            return;
        }
        Act::Outside(n) => {
            answer_dialogs(h, n);
            return edit_from_outside(h, n);
        }
        Act::Elapse => return h.elapse(),
        Act::Preedit(is_shown) => {
            let text = if is_shown { "へんかん" } else { "" }.to_owned();
            Input::Preedit(Preedit { text, ..Preedit::default() })
        }
        Act::FillDisk(is_full) => return h.is_disk_full = is_full,
        Act::Click { window, at, extend, clicks } => {
            let (x, y) = within(window, at);
            Input::Click { window: pane(window).id, x, y, extend, clicks }
        }
        Act::Drag { window, at } => {
            let (x, y) = within(window, at);
            Input::Drag { window: pane(window).id, x, y }
        }
        Act::Release => Input::Release,
        Act::ClickField(at) => Input::ClickField { x: frame.bottom_rect.width * at },
        Act::Scroll { window, rows } => Input::Scroll { window: pane(window).id, rows },
        Act::ScrollTo { window, progress } => Input::ScrollTo { window: pane(window).id, progress },
        Act::Border { border: n, at, is_done } => {
            let Some(border) = border(n) else { return };
            Input::DragBorder { border: border.id.clone(), at: at * 100., is_done }
        }
        Act::ResetBorder(n) => {
            let Some(border) = border(n) else { return };
            Input::ResetBorder { border: border.id.clone() }
        }
        Act::Tab { tab, to, closes } => {
            let Some(bar) = frame.tabs.as_ref().filter(|bar| !bar.tabs.is_empty()) else { return };
            let buffer = bar.tabs[tab % bar.tabs.len()].buffer;
            match to {
                Some(to) => Input::MoveTab { buffer, to },
                None if closes => Input::Press { window: None, action: Action::Close(buffer) },
                None => Input::Press { window: None, action: Action::Show(buffer) },
            }
        }
        Act::Resize(width, height) => Input::Resize { width, height, line_height: 1., sizes: SIZES },
        Act::Activate(is_active) => Input::Host(HostEvent::Activated(is_active)),
        Act::Close => Input::Host(HostEvent::CloseRequested),
    };
    let _ = h.send(input);
}

/// 何の後でも成り立つこと。
fn check(h: &Harness) -> Result<(), TestCaseError> {
    let frame = h.frame();
    prop_assert_eq!(frame.windows.iter().filter(|w| w.is_active).count(), 1);
    for w in &frame.windows {
        for row in &w.rows {
            prop_assert!(row.spans.iter().all(|(s, _)| row.text.get(s.clone()).is_some()));
        }
        if let Some(c) = w.cursor {
            prop_assert!(w.rows[c.row].text.is_char_boundary(c.byte));
        }
    }
    Ok(())
}

proptest! {
    /// マウス、時計、閉じる操作、書けないディスクを、打鍵に混ぜる。
    #[test]
    fn anything_at_any_time_keeps_the_editor_sound(
        acts in prop::collection::vec(act(), 0..80),
        line_wrapping: bool,
    ) {
        let body = "fn main() {\n    let 日本 = \"語\"; // x\n}\n".repeat(20);
        let mut h = Harness::new(&format!("|{body}"));
        h.write("b.txt", "b\n");
        h.editor.open(root().join("b.txt"));
        h.settle();
        h.editor.configure(Settings { line_wrapping, show_file_tabs: true, ..Settings::default() });
        for act in &acts {
            perform(&mut h, act);
            answer_tasks(&mut h);
            check(&h)?;
            // 終えると決めても、画面が閉じるまでは、入力が届く
            h.effects.retain(|e| !matches!(e, Effect::Quit));
        }
        for (_, buffer) in h.editor.buffers() {
            prop_assert_eq!(buffer.text().structure_errors(), Vec::<String>::new());
        }
        // どんな途中からでも抜けられ、選択は、離せば止まる
        h.keys("C-g C-g C-g");
        prop_assert!(h.editor.prompt().is_none() && !h.editor.is_searching());
        // 履歴のような一覧は、少し後の更新で、今いる所へカーソルを移す。それを、離した後の動きと取り違えない
        h.elapse();
        perform(&mut h, &Act::Click { window: 0, at: (0.1, 0.1), extend: false, clicks: 1 });
        perform(&mut h, &Act::Drag { window: 0, at: (0.1, 1.5) });
        let _ = h.send(Input::Release);
        let before = h.editor.view().cursor();
        h.elapse();
        prop_assert_eq!(h.editor.view().cursor(), before);
    }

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
            check(&h)?;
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
