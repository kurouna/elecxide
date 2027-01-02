use agent::{
    Change, Choice, Event, Place, Press, Rest, Speaker, State, Step, StepState, Talk, ToolChange,
    ToolContent, ToolKind, ToolState, document, question_name,
};
use constants::agent::{LINE_CHARS, OPEN_LINES};
use style::Face;

use ::document::{Block, Content, Document, Rich, typeset};

use crate::{agent_says, question, root, sheet, tool};

fn talk() -> Talk {
    let mut talk = Talk::default();
    talk.root = root();
    talk.state = State::Idle;
    talk
}

/// 押せる所の文字と、押したら起こること。
fn presses(talk: &Talk) -> Vec<(String, Press)> {
    let sheet = sheet(talk);
    let press = |(at, to): &(std::ops::Range<usize>, String)| {
        (sheet.text[at.clone()].to_owned(), Press::parse(to).expect("a press"))
    };
    sheet.form.links.iter().map(press).collect()
}

fn edit(old: Option<&str>, new: &str) -> ToolChange {
    let change = Change::new(root().join("a.rs"), old, new);
    ToolChange {
        kind: Some(ToolKind::Edit),
        content: Some(vec![ToolContent::Change(change)]),
        ..tool("t", ToolState::Done)
    }
}

#[test]
fn an_empty_talk_tells_what_to_do() {
    assert!(sheet(&talk()).text.starts_with("Ready."));
    let mut talk = Talk::default();
    assert_eq!(sheet(&talk).text, "Starting…");
    talk.end();
    assert!(sheet(&talk).text.starts_with("Not running."));
}

#[test]
fn what_was_said_is_shown_in_order() {
    let mut talk = talk();
    talk.asked("do **it**\n".into());
    talk.take(agent_says("sure"));
    assert_eq!(sheet(&talk).text, "do **it**\n\nsure\n\nWorking…", "頼んだ文は、打ったまま見せる");
    talk.state = State::Stopping;
    assert!(sheet(&talk).text.ends_with("Stopping…"));
    talk.take(Event::Rested(Rest::Stopped));
    assert!(sheet(&talk).text.ends_with("sure\n\nStopped"));
}

/// 許可のボタンに見せかけたリンクを書かれても、押したら開くだけのリンクになる。
#[test]
fn a_link_of_the_agent_is_only_a_link() {
    let forged = Press::Answer { question: 1, answer: "yes".into() }.to_link();
    for to in [&*forged, "https://example.com", ""] {
        let mut talk = talk();
        talk.take(agent_says(&format!("<{to}>")));
        assert_eq!(presses(&talk), [(format!("<{to}>"), Press::Link(to.into()))]);
        // 道具の出した文も
        let mut talk = self::talk();
        let content = Some(vec![ToolContent::Text(format!("<{to}>"))]);
        talk.take(Event::Tool(ToolChange { content, ..tool("t", ToolState::Done) }));
        talk.fold(0);
        assert_eq!(presses(&talk)[1].1, Press::Link(to.into()));
    }
}

#[test]
fn thoughts_are_folded() {
    let mut talk = talk();
    talk.take(Event::Said { who: Speaker::Thought, message: None, text: "secret".into() });
    assert_eq!(sheet(&talk).text, "▸ Thought");
    assert_eq!(presses(&talk), [("Thought".into(), Press::Fold(0))]);
    talk.fold(0);
    assert_eq!(sheet(&talk).text, "▾ Thought\n\nsecret");
    talk.fold(0);
    assert!(talk.is_folded(0));
}

#[test]
fn a_tool_shows_its_state_kind_and_places() {
    let mut talk = talk();
    let places =
        [("a.rs", Some(4)), ("title", None)].map(|(name, line)| Place { path: root().join(name), line });
    talk.take(Event::Tool(ToolChange {
        places: Some(places.into()),
        kind: Some(ToolKind::Read),
        ..tool("t", ToolState::Running)
    }));
    assert_eq!(sheet(&talk).text, "● Read title of t  a.rs:5", "題にある名前は繰り返さない");
    let open = |name: &str, line| Press::Open { path: root().join(name), line };
    assert_eq!(
        presses(&talk),
        [("title".into(), open("title", None)), ("a.rs:5".into(), open("a.rs", Some(4)))]
    );
    for (state, mark) in [(ToolState::Waiting, "○"), (ToolState::Done, "✓"), (ToolState::Failed, "✗")] {
        talk.take(Event::Tool(tool("t", state)));
        assert!(sheet(&talk).text.starts_with(mark));
    }
}

/// 尋ねている間は、題だけでなく、することのすべてを見せる。
#[test]
fn a_question_shows_everything_it_is_about() {
    let mut talk = talk();
    // 答えた後なら省く長さ
    let (long, tail) = ("c".repeat(LINE_CHARS + 1) + "end", "the last line");
    let mut change = edit(Some("a"), &format!("{}{long}\n{tail}\n", "b\n".repeat(OPEN_LINES)));
    change.command = Some("rm -rf x\nls".into());
    talk.asked("go".into());
    talk.take(Event::Asked(question(3, change)));
    let shown = sheet(&talk);
    assert!(shown.text.contains("rm -rf x\nls") && !shown.text.contains(" more"), "{}", shown.text);
    assert!(shown.text.contains(&long) && shown.text.contains(tail));
    assert!(
        shown.text.contains("Allow this?  [Allow]    [Reject]")
            && shown.text.ends_with("Waiting for your answer")
    );
    let answer = |answer: &str| Press::Answer { question: 3, answer: answer.into() };
    let presses = presses(&talk);
    assert_eq!(
        presses[presses.len() - 2..],
        [("[Allow]".into(), answer("yes")), ("[Reject]".into(), answer("no"))]
    );
    talk.answered(3, "yes");
    let shown = sheet(&talk).text;
    assert!(!shown.contains("Allow this?") && !shown.contains("rm -rf") && shown.contains("more lines"));
}

#[test]
fn a_change_is_shown_as_lines() {
    let old: String = (0..20).map(|i| format!("{i}\r\n")).collect();
    let new = old.replace("3\r\n", "x\r\n").replace("\n15\r\n", "\n15\r\ny\r\n").replacen("1x", "13", 1);
    let mut talk = talk();
    talk.take(Event::Tool(edit(Some(&old), &new)));
    let shown = sheet(&talk);
    assert_eq!(
        shown.text,
        "✓ Edit title of t\n\na.rs\n\n  1\n  2\n- 3\n+ x\n  4\n  5\n⋯\n  14\n  15\n+ y\n  16\n  17"
    );
    let of = |face| {
        shown
            .spans
            .iter()
            .filter(|(_, f)| *f == face)
            .map(|(at, _)| &shown.text[at.clone()])
            .collect::<Vec<_>>()
    };
    assert_eq!((of(Face::Removed), of(Face::Added)), (vec!["- 3"], vec!["✓", "+ x", "+ y"]));
}

#[test]
fn a_long_change_is_cut_until_it_is_opened() {
    let mut talk = talk();
    talk.take(Event::Tool(edit(None, &"n\n".repeat(30))));
    let shown = sheet(&talk).text;
    assert!(shown.ends_with("+ n\n\n… 19 more lines"), "{shown}");
    talk.fold(0);
    assert_eq!(sheet(&talk).text.matches("+ n").count(), 30);
    // 開いても、限りはある
    let mut talk = self::talk();
    talk.take(Event::Tool(ToolChange {
        content: Some(vec![ToolContent::Text("n\n".repeat(5000))]),
        ..tool("t", ToolState::Done)
    }));
    talk.fold(0);
    let shown = sheet(&talk).text;
    assert!(shown.contains("… 4500 more lines") && shown.lines().count() < 600);
}

#[test]
fn the_plan_the_queue_and_the_ways_to_sign_in_come_last() {
    let mut talk = talk();
    let step = |text: &str, state| Step { text: text.into(), state };
    talk.take(Event::Plan(vec![step("a", StepState::Done), step("b", StepState::Running)]));
    talk.take(agent_says("x"));
    talk.enqueue("later".into());
    assert_eq!(sheet(&talk).text, "x\n\nPlan\n\n☑ a\n☐ b\n\nNext  [take back]\n\nlater");
    assert_eq!(presses(&talk), [("[take back]".into(), Press::Unqueue(1))]);
    talk.take(Event::Plan(vec![step("a", StepState::Done)]));
    assert!(!sheet(&talk).text.contains("Plan"), "済んだものは見せない");
    let mut talk = self::talk();
    talk.take(Event::SignIn {
        methods: vec![Choice { id: "k".into(), name: "Log in".into(), about: "in a browser".into() }],
        reason: String::new(),
    });
    assert_eq!(
        (sheet(&talk).text.as_str(), &talk.state),
        ("Sign in to go on\n\n[Log in]  in a browser", &State::SigningIn)
    );
    assert_eq!(presses(&talk), [("[Log in]".into(), Press::SignIn("k".into()))]);
    talk.take(Event::Ready);
    assert!(presses(&talk).is_empty());
}

/// 種類と同じ動詞も、題の行にあるファイルも、2 度は書かない。
#[test]
fn a_tool_does_not_repeat_itself() {
    let mut talk = talk();
    let places = Some(vec![Place { path: root().join("a.rs"), line: Some(1) }]);
    talk.take(Event::Tool(ToolChange { title: Some("Edit a.rs".into()), places, ..edit(None, "x") }));
    let text = sheet(&talk).text;
    assert!(text.starts_with("✓ Edit a.rs") && text.matches("a.rs").count() == 2, "{text}");
    // 頭の文字が同じだけのものは、削らない
    let readme =
        ToolChange { kind: Some(ToolKind::Read), title: Some("Readme".into()), ..tool("r", ToolState::Done) };
    talk.take(Event::Tool(readme));
    assert!(sheet(&talk).text.contains("Read Readme"));
}

/// 触っているファイルは、題の行からいつでも開ける。題に名前があれば、その名前を押す。
#[test]
fn every_file_of_a_tool_can_be_opened() {
    let open = |name: &str, line| Press::Open { path: root().join(name), line };
    let presses = |title: &str, places: &[(&str, Option<usize>)], change: ToolChange| {
        let mut talk = talk();
        let place = |(name, line): &(&str, _)| Place { path: root().join(name), line: *line };
        let places = Some(places.iter().map(place).collect());
        talk.take(Event::Tool(ToolChange { title: Some(title.into()), places, ..change }));
        (sheet(&talk).text.lines().next().unwrap_or_default().to_owned(), self::presses(&talk))
    };
    let read = || ToolChange { kind: Some(ToolKind::Read), ..tool("t", ToolState::Done) };
    let named = |text: &str, press| (text.to_owned(), press);

    let (line, all) = presses("Edit a.rs", &[("a.rs", None)], edit(None, "x"));
    assert_eq!(line, "✓ Edit a.rs");
    assert_eq!(all, [named("Edit", Press::Fold(0)), named("a.rs", open("a.rs", None))]);
    // 中身の無い道具でも
    let (line, all) = presses("Read a.rs", &[("a.rs", None)], read());
    assert_eq!((&*line, all), ("✓ Read a.rs", vec![named("a.rs", open("a.rs", None))]));
    // 全体の名前で書いてあっても、2 つあっても、行の番号まで書いてあっても
    let whole = root().join("a.rs").display().to_string();
    let title = format!("copy {whole} to `b.rs:3` now");
    let (line, all) = presses(&title, &[("b.rs", Some(2)), ("a.rs", None)], edit(None, "x"));
    assert_eq!(line, format!("✓ Edit {title}"));
    let opens = [named(&whole, open("a.rs", None)), named("b.rs:3", open("b.rs", Some(2)))];
    assert_eq!(all.iter().filter(|(_, p)| *p != Press::Fold(0)).take(2).cloned().collect::<Vec<_>>(), opens);
    // 名前の一部が同じだけの、別のファイル
    for title in ["data.rs", "a.rs.bak", "sub/a.rs", "a.rs_"] {
        let (line, all) = presses(title, &[("a.rs", None)], read());
        assert_eq!(line, format!("✓ Read {title}  a.rs"));
        assert_eq!(all, [named("a.rs", open("a.rs", None))]);
    }
    // 同じものを 2 度は出さない
    let (line, all) = presses("x", &[("a.rs", None), ("a.rs", None)], read());
    assert_eq!((&*line, all.len()), ("✓ Read x  a.rs", 1));
    // 相対パスでも、同じファイル
    let short = Some(vec![
        Place { path: "a.rs".into(), line: None },
        Place { path: root().join("a.rs"), line: None },
    ]);
    let mut talk = talk();
    talk.take(Event::Tool(ToolChange { title: Some("x".into()), places: short, ..read() }));
    assert_eq!(sheet(&talk).text.lines().next(), Some("✓ Read x  a.rs"));
    let place = Some(vec![Place { path: "a.rs".into(), line: None }]);
    talk.take(Event::Tool(ToolChange { title: Some("x".into()), places: place, ..edit(None, "new") }));
    assert_eq!(sheet(&talk).text.matches("a.rs").count(), 1, "題の行にあるので、書き換えには繰り返さない");
    // 書き方の違うものが並んでいても、全体の名前で題にあっても
    let whole = root().join("a.rs");
    let both = || Some(["a.rs".into(), whole.clone()].map(|path| Place { path, line: None }).to_vec());
    for (title, line) in [
        ("x", "✓ Edit x  a.rs".to_owned()),
        (&*format!("{}", whole.display()), format!("✓ Edit {}", whole.display())),
    ] {
        let mut talk = self::talk();
        talk.take(Event::Tool(ToolChange { title: Some(title.into()), places: both(), ..edit(None, "new") }));
        assert_eq!(sheet(&talk).text.lines().next(), Some(&*line));
        assert_eq!(sheet(&talk).text.matches("a.rs").count(), 1, "{title}");
    }
}

/// 大きすぎる行の番号でも、落ちない。
#[test]
fn any_line_number_can_be_shown() {
    let mut talk = talk();
    let places = Some(vec![Place { path: root().join("a.rs"), line: Some(usize::MAX) }]);
    talk.take(Event::Tool(ToolChange { places, ..tool("t", ToolState::Done) }));
    assert!(sheet(&talk).text.contains("a.rs:"));
}

#[test]
fn an_old_plan_goes_with_the_next_request() {
    let mut talk = talk();
    talk.take(Event::Plan(vec![Step { text: "first".into(), state: StepState::Running }]));
    talk.take(Event::Rested(Rest::Finished));
    assert!(sheet(&talk).text.contains("first"), "途中で終わったことが分かる");
    talk.asked("next".into());
    assert!(!sheet(&talk).text.contains("first"));
}

/// 並びを変えたり隠したりした文字も、見えているとおりのものを許すことになる。
#[test]
fn hidden_characters_are_shown() {
    let mut talk = talk();
    let mut change = edit(None, "a\u{200b}b");
    change.title = Some("safe\u{202e}x".into());
    change.command = Some("echo ok\r\u{1b}[2Krm -rf x\r\nls\t日本".into());
    talk.asked("go".into());
    talk.take(Event::Asked(question(1, change)));
    let shown = sheet(&talk).text;
    for part in ["safe<U+202E>x", "echo ok<U+000D><U+001B>[2Krm -rf x\nls\t日本", "+ a<U+200B>b"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
}

/// 題は、エージェントの付けた文。渡すものそのものを見せる。
#[test]
fn a_question_shows_what_is_passed_to_the_tool() {
    let mut talk = talk();
    let input = Some("{ \"to\": \"someone\" }".to_owned());
    talk.asked("go".into());
    talk.take(Event::Asked(question(1, ToolChange { input, ..tool("t", ToolState::Waiting) })));
    assert!(sheet(&talk).text.contains("{ \"to\": \"someone\" }"));
    talk.answered(1, "yes");
    assert!(!sheet(&talk).text.contains("someone"), "答えたら畳む");
}

/// 1 行に詰めたファイルでも、会話は太らない。
#[test]
fn a_huge_line_is_cut() {
    let mut talk = talk();
    let huge = "x".repeat(2_000_000);
    talk.take(Event::Tool(edit(Some(&huge), &format!("{huge}y"))));
    talk.fold(0);
    let shown = sheet(&talk).text;
    assert!(shown.len() < 3000 && shown.contains("bytes more"), "{}", shown.len());
}

/// 取っておいた形は、変わった項目だけ組み直す。
#[test]
fn only_what_changed_is_read_again() {
    let mut talk = talk();
    let reads = std::cell::Cell::new(0);
    let count = |talk: &Talk| {
        reads.set(0);
        _ = agent::document(&talk.clone(), &|text| {
            reads.set(reads.get() + 1);
            crate::read(text)
        });
        reads.get()
    };
    for i in 0..50 {
        talk.take(agent_says(&format!("say {i}")));
        talk.take(Event::Tool(tool(&format!("t{i}"), ToolState::Done)));
    }
    assert_eq!(count(&talk), 50);
    talk.take(agent_says("last"));
    assert_eq!(count(&talk), 1);
    talk.take(agent_says(" words"));
    assert_eq!((count(&talk), count(&talk)), (1, 0));
    assert!(sheet(&talk).text.ends_with("last words"));
}

/// 差が無くても、何を許すのかが分かる。
#[test]
fn a_question_about_no_difference_says_so() {
    let mut talk = talk();
    let mut change = edit(Some("a\n"), "a\n");
    change.input = Some("{ \"path\": \"a.rs\" }".into());
    talk.asked("go".into());
    talk.take(Event::Asked(question(1, change)));
    let shown = sheet(&talk).text;
    assert!(shown.contains("Nothing would change") && shown.contains("\"path\""), "{shown}");
}

/// こちらで選べる方法が無ければ、端末で打つ行を見せる。知らない相手には、行の代わりに文で伝える。
#[test]
fn signing_in_elsewhere_is_explained() {
    for (line, shown) in [
        (
            Some("x login"),
            "Sign in to go on\n\nRun this in a terminal, then press Start again\n\nx login\n\n[Start again]",
        ),
        (
            None,
            "Sign in to go on\n\nSign in with the agent's own command, then press Start again\n\n[Start again]",
        ),
    ] {
        let mut talk = talk();
        talk.sign_in_line = line;
        talk.take(Event::SignIn { methods: Vec::new(), reason: String::new() });
        assert_eq!(sheet(&talk).text, shown);
        assert_eq!(presses(&talk), [("[Start again]".into(), Press::StartAgain)]);
        talk.end();
        assert!(presses(&talk).is_empty());
    }
}

/// 名前ではなく、つなぎ方で見分ける。同じ名前で行を替えた相手は、別のもの。
#[test]
fn only_known_connections_have_a_line_to_sign_in() {
    let claude = agent::PRESETS.iter().find(|p| p.name == "Claude").expect("a preset");
    assert_eq!(agent::sign_in_line(&claude.connection), Some("claude auth login"));
    let own = agent::Connection::Acp { line: "my-claude".into() };
    assert_eq!(agent::sign_in_line(&own), None);
}

/// 何をすればよいかを知っているのは、断った相手だけのことがある。
#[test]
fn the_reason_to_sign_in_is_shown_on_one_line() {
    let mut talk = talk();
    talk.take(Event::SignIn { methods: Vec::new(), reason: "Run\n\u{202e}foo login".into() });
    let text = sheet(&talk).text;
    assert!(text.starts_with("Sign in to go on\n\nRun ") && text.contains("foo login\n\n"), "{text}");
    assert!(!text.contains('\u{202e}'));
    talk.take(Event::Ready);
    assert!(!sheet(&talk).text.contains("foo login"));
}

#[test]
fn the_folder_comes_first() {
    let mut talk = Talk::default();
    talk.folder = "~/a\nb".into();
    talk.take(Event::Ready);
    assert!(sheet(&talk).text.starts_with("Works in ~/a b\n\nReady. Type below, and press Enter to send.\n"));
}

/// 問いの始まりの名前を、エージェントの書いたものに名乗らせない。画像も読みに行かせない。
#[test]
fn what_the_agent_wrote_has_no_names_and_no_pictures() {
    let read = |text: &str| {
        let named = Block { ids: vec![question_name(1)], ..Block::new(0, Content::Rule) };
        let images = vec!["https://a.example/x.png".into()];
        let figure = Content::Figure { images, text: Rich::plain(text) };
        Document { blocks: vec![named, Block::new(0, figure)] }
    };
    let mut talk = talk();
    talk.take(agent_says("look"));
    talk.take(Event::Said { who: Speaker::Thought, message: None, text: "look".into() });
    talk.fold(1);
    let mut document = document(&talk, &read);
    let (mut names, mut figures) = (Vec::new(), 0);
    document.each_block(&mut |block| {
        names.append(&mut block.ids);
        figures += usize::from(matches!(block.content, Content::Figure { .. }));
    });
    assert_eq!((names, figures), (Vec::new(), 0));
    assert_eq!(typeset(&document).text.matches("look").count(), 2);
}

/// 道具は、触った所をいくつでも知らせてくる。
#[test]
fn many_places_take_time_in_proportion() {
    let place = |n: usize| Place { path: root().join(format!("{n}.rs")), line: None };
    let places = (0..10_000).chain(0..10_000).map(place).collect();
    let (mut talk, kind) = (talk(), Some(ToolKind::Delete));
    talk.asked("go".into());
    stopwatch::within(std::time::Duration::from_secs(5), || {
        talk.take(Event::Tool(ToolChange { kind, places: Some(places), ..tool("t", ToolState::Done) }));
        talk.take(Event::Rested(Rest::Finished));
        sheet(&talk).text.len()
    });
    let pressed = presses(&talk);
    let named = |name: &str| pressed.iter().filter(|(text, _)| text == name).count();
    assert_eq!((named("0.rs"), named("9999.rs")), (2, 1), "触った所に 1 度ずつ。まとめは、初めの方だけ");
    assert!(sheet(&talk).text.contains(&format!("and {} more", 10_000 - constants::agent::EDITED_MAX)));
}
