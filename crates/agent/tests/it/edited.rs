//! 番の終わりに並べる、道具が変えたファイル。

use std::path::PathBuf;

use agent::{
    Change, Entry, Event, Place, Press, Rest, State, Talk, ToolChange, ToolContent, ToolKind, ToolState,
};

use crate::{root, sheet, tool};

fn talk() -> Talk {
    let mut talk = Talk::default();
    (talk.root, talk.state) = (root(), State::Idle);
    talk.asked("go".into());
    talk
}

fn touches(id: &str, kind: ToolKind, state: ToolState, paths: &[&str]) -> Event {
    let places = paths.iter().map(|path| Place { path: root().join(path), line: Some(3) }).collect();
    Event::Tool(ToolChange { kind: Some(kind), places: Some(places), ..tool(id, state) })
}

fn writes(id: &str, path: &str, old: &str, new: &str) -> Event {
    let change = ToolContent::Change(Change::new(root().join(path), Some(old), new));
    Event::Tool(ToolChange {
        kind: Some(ToolKind::Edit),
        content: Some(vec![change]),
        ..tool(id, ToolState::Done)
    })
}

fn edited(talk: &Talk) -> Vec<Vec<PathBuf>> {
    let files = |entry: &Entry| match entry {
        Entry::Edited(files) => Some(files.clone()),
        _ => None,
    };
    talk.entries().filter_map(files).collect()
}

fn names(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|name| root().join(name)).collect()
}

#[test]
fn what_the_tools_changed_is_listed_once() {
    use ToolKind::{Delete, Edit, Move, Read, Run};
    use ToolState::{Done, Failed, Running};
    let mut talk = talk();
    for event in [
        writes("1", "a.rs", "x", "y"),
        touches("2", Read, Done, &["read.rs"]),
        touches("3", Edit, Failed, &["failed.rs"]),
        touches("4", Move, Done, &["old.rs", "new.rs"]),
        touches("5", Delete, Done, &["gone.rs"]),
        touches("6", Edit, Done, &["a.rs", "b.rs"]),
        // コマンドが何を書き換えたかは、分からない
        touches("7", Run, Done, &["run.rs"]),
        writes("8", "same.rs", "x", "x"),
        touches("9", Edit, Running, &["unfinished.rs"]),
    ] {
        talk.take(event);
    }
    assert_eq!(edited(&talk), Vec::<Vec<PathBuf>>::new(), "番の間は出さない");
    talk.take(Event::Rested(Rest::Finished));
    assert_eq!(edited(&talk), [names(&["a.rs", "new.rs", "gone.rs", "b.rs"])]);
}

/// 書いたパスが相対でも、同じファイル。
#[test]
fn a_relative_path_is_of_the_folder() {
    let mut talk = talk();
    let places = Some(vec![Place { path: "a.rs".into(), line: None }]);
    let kind = Some(ToolKind::Edit);
    talk.take(Event::Tool(ToolChange { kind, places, ..tool("1", ToolState::Done) }));
    talk.take(touches("2", ToolKind::Edit, ToolState::Done, &["a.rs"]));
    talk.take(Event::Rested(Rest::Finished));
    assert_eq!(edited(&talk), [names(&["a.rs"])]);
}

/// やめても、落ちても、そこまでに変えたものは見直せる。
#[test]
fn every_end_of_a_turn_lists_them() {
    let ends: [fn(&mut Talk); 4] = [
        |talk| talk.take(Event::Rested(Rest::Finished)),
        |talk| talk.take(Event::Rested(Rest::Stopped)),
        |talk| talk.take(Event::Rested(Rest::CutShort("no".into()))),
        Talk::end,
    ];
    for (n, end) in ends.into_iter().enumerate() {
        let mut talk = talk();
        talk.take(touches("1", ToolKind::Edit, ToolState::Done, &["a.rs"]));
        end(&mut talk);
        assert_eq!(edited(&talk), [names(&["a.rs"])], "{n}");
        talk.end();
        assert_eq!(edited(&talk).len(), 1, "1 つの番に 1 度だけ");
    }
}

#[test]
fn each_turn_lists_its_own() {
    let mut talk = talk();
    talk.take(touches("1", ToolKind::Edit, ToolState::Done, &["a.rs"]));
    talk.take(Event::Rested(Rest::Finished));
    talk.asked("more".into());
    talk.take(Event::Rested(Rest::Finished));
    assert_eq!(edited(&talk).len(), 1, "変えていない番には出さない");
    talk.asked("again".into());
    talk.take(touches("2", ToolKind::Edit, ToolState::Done, &["b.rs"]));
    talk.take(Event::Rested(Rest::Finished));
    assert_eq!(edited(&talk), [names(&["a.rs"]), names(&["b.rs"])]);
}

/// 流れ込んだ前の話のものは、数えない。
#[test]
fn what_was_done_before_is_not_listed() {
    let mut talk = Talk::default();
    talk.root = root();
    talk.start(true);
    talk.take(touches("1", ToolKind::Edit, ToolState::Done, &["a.rs"]));
    talk.take(Event::Opened { id: "s".into(), remembers: true, holds: None, later: agent::Later::Listed });
    talk.take(Event::Ready);
    talk.asked("go".into());
    talk.take(touches("2", ToolKind::Edit, ToolState::Done, &["b.rs"]));
    talk.take(Event::Rested(Rest::Finished));
    assert_eq!(edited(&talk), [names(&["b.rs"])]);
}

fn presses(talk: &Talk) -> Vec<(String, Press)> {
    let sheet = sheet(talk);
    let links = sheet.form.links.iter();
    links.map(|(at, to)| (sheet.text[at.clone()].to_owned(), Press::parse(to).expect("a press"))).collect()
}

#[test]
fn the_line_leads_to_each_file_and_to_git() {
    let mut talk = talk();
    talk.take(touches("1", ToolKind::Edit, ToolState::Done, &["src/a.rs", "b\u{202e}.rs"]));
    talk.take(Event::Rested(Rest::Finished));
    let text = sheet(&talk).text;
    let src = PathBuf::from("src").join("a.rs").display().to_string();
    let src = if cfg!(windows) { "src/a.rs".to_owned() } else { src };
    let line = format!("Edited with tools: {src}  b<U+202E>.rs  · See all changes in Git");
    assert!(text.ends_with(&line), "{text}");
    let entry = talk.entries().count() - 1;
    let presses = presses(&talk);
    let [.., a, b, all] = &presses[..] else { panic!("{presses:?}") };
    assert_eq!((&a.1, &b.1), (&Press::Compare { entry, file: 0 }, &Press::Compare { entry, file: 1 }));
    assert_eq!((all.0.as_str(), &all.1), ("See all changes in Git", &Press::Changes(entry)));
    assert_eq!(talk.edited(entry).map(<[_]>::len), Some(2));
    assert_eq!((talk.edited(0), talk.edited(99)), (None, None));
}

#[test]
fn a_long_list_is_cut() {
    for (count, rest) in [(10, None), (11, Some("  and 1 more  · See")), (15, Some("  and 5 more  · See"))]
    {
        let mut talk = talk();
        let names: Vec<String> = (0..count).map(|n| format!("f{n}.rs")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        talk.take(touches("1", ToolKind::Edit, ToolState::Done, &names));
        talk.take(Event::Rested(Rest::Finished));
        let text = sheet(&talk).text;
        let line = text.lines().last().expect("a line");
        assert!(line.contains("f9.rs") && !line.contains("f10.rs"), "{line}");
        assert!(rest.map_or(!line.contains("more"), |rest| line.contains(rest)), "{line}");
        assert_eq!(
            talk.edited(talk.entries().count() - 1).map(<[_]>::len),
            Some(count),
            "比べるときは、すべてを動ける"
        );
    }
}
