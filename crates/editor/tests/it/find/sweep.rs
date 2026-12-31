//! 元: elecxzy `keybinds/GrepReplaceCommands.test.ts`、`utils/results/replacePlan.test.ts`

use constants::search::LINE_BYTES;
use editor::{Bottom, Effect, FileMatches, HostEvent, Input, MatchedLine, Reply, SearchSummary, Task};
use proptest::prelude::*;
use testkit::{Harness, root};

/// `files` を書き、`pattern` の一致が `*grep*` に並び終えたところ。`pattern` は、どの行にも合う文字の並び。
fn searched(pattern: &str, files: &[(&str, &str)]) -> Harness {
    let mut h = Harness::new("|");
    for (name, content) in files {
        h.write(name, content);
    }
    h.command("grep").type_text(pattern).keys("Enter Enter Enter");
    let start = h.effects.iter().rev().find_map(|e| match e {
        Effect::Start(request, Task::Grep(query)) => Some((*request, query.pattern().expect("pattern"))),
        _ => None,
    });
    let (request, pattern) = start.expect("grep");
    let found = files.iter().map(|(name, content)| {
        let lines = content.lines().enumerate().map(|(line, whole)| {
            // 本物も、長い行は初めだけを見せる
            let text = &whole[..whole.floor_char_boundary(LINE_BYTES)];
            let found = pattern.matches_in(text).collect();
            MatchedLine { line, text: text.into(), is_cut: text.len() < whole.len(), found }
        });
        let lines = lines.filter(|l| !l.found.is_empty()).collect();
        FileMatches { path: root().join(name), name: (*name).into(), encoding: "utf-8".into(), lines }
    });
    let found = found.collect();
    let _ = h.send(Input::Host(HostEvent::Reply { request, reply: Reply::Matches(found), done: false }));
    let end = Reply::Searched(SearchSummary::default());
    let _ = h.send(Input::Host(HostEvent::Reply { request, reply: end, done: true }));
    h
}

fn replacing(pattern: &str, to: &str, files: &[(&str, &str)]) -> Harness {
    let mut h = searched(pattern, files);
    h.keys("r").type_text(to).keys("Enter");
    h
}

fn text_of(h: &Harness, name: &str) -> String {
    let buffer = h.editor.buffers().find(|(_, b)| b.name == name);
    buffer.map(|(_, b)| b.text().to_string()).unwrap_or_else(|| "(closed)".into())
}

fn prompt(h: &Harness) -> String {
    match h.frame().bottom {
        Bottom::Echo(text) => text,
        other => panic!("{other:?}"),
    }
}

#[test]
fn asking_in_file_after_file() {
    let mut h = replacing("foo", "bar", &[("a.txt", "x foo\ny\nfoo foo"), ("b.txt", "foo")]);
    assert_eq!((h.editor.buffer().name.as_str(), h.state().as_str()), ("a.txt", "x foo|\ny\nfoo foo"));
    assert!(prompt(&h).contains("Query replacing foo with bar in a.txt"), "{}", prompt(&h));
    h.keys("y n y");
    assert_eq!(h.editor.buffer().name, "b.txt");
    h.keys("Space");
    assert_eq!((text_of(&h, "a.txt").as_str(), text_of(&h, "b.txt").as_str()), ("x bar\ny\nfoo bar", "bar"));
    assert_eq!(h.message(), "Replaced 3 occurrences in 2 files; 2 files not saved yet");
    assert_eq!((h.disk("a.txt"), h.disk("b.txt")), ("x foo\ny\nfoo foo", "foo"), "保存はしない");
}

/// 見せているのは初めだけでも、置き換えるのは行の全部。
#[test]
fn a_line_cut_in_the_list_is_replaced_to_its_end() {
    let long = format!("foo{}foo", "あ".repeat(LINE_BYTES));
    let mut h = replacing("foo", "bar", &[("a.txt", &long)]);
    h.keys("!");
    assert_eq!(text_of(&h, "a.txt"), long.replace("foo", "bar"));
    assert_eq!(h.message(), "Replaced 2 occurrences in 1 file; 1 file not saved yet");
}

#[test]
fn line_endings_stay_as_they_were() {
    let mut h = replacing("foo$", "bar", &[("a.txt", "foo\r\nx foo\r\n")]);
    h.keys("! C-x C-s");
    assert_eq!(h.disk("a.txt"), "bar\r\nx bar\r\n");
}

#[test]
fn the_list_stays_in_its_pane() {
    let mut h = replacing("foo", "bar", &[("a.txt", "foo")]);
    assert_eq!(h.frame().windows.len(), 2);
    h.keys("y C-x o");
    assert_eq!(h.editor.buffer().name, "*grep*");
}

#[test]
fn the_rest_of_a_file_and_of_all_files() {
    let files = [("a.txt", "foo foo"), ("b.txt", "foo foo"), ("c.txt", "foo\nfoo")];
    let mut h = replacing("foo", "z", &files);
    h.keys("!");
    assert_eq!((text_of(&h, "a.txt").as_str(), h.editor.buffer().name.as_str()), ("z z", "b.txt"));
    h.keys("Y");
    assert_eq!((text_of(&h, "b.txt").as_str(), text_of(&h, "c.txt").as_str()), ("z z", "z\nz"));
    assert_eq!(h.message(), "Replaced 6 occurrences in 3 files; 3 files not saved yet");
    h.keys("C-/");
    assert_eq!(h.text(), "foo foo", "1 回の undo で、そのファイルの全部が戻る");
}

#[test]
fn skipping_a_file_and_stopping() {
    let files = [("a.txt", "foo foo"), ("b.txt", "foo foo"), ("c.txt", "foo")];
    let mut h = replacing("foo", "z", &files);
    h.keys("N .");
    assert_eq!((text_of(&h, "a.txt").as_str(), text_of(&h, "b.txt").as_str()), ("foo foo", "z foo"));
    assert_eq!(text_of(&h, "c.txt"), "(closed)", "まだ開いていない");
    assert_eq!(h.message(), "Replaced 1 occurrence in 1 file; 1 file not saved yet");
    for key in ["q", "Enter", "C-g", "Escape"] {
        let mut h = replacing("foo", "z", &files);
        h.keys("y").keys(key);
        assert_eq!((text_of(&h, "a.txt").as_str(), h.editor.is_searching()), ("z foo", false), "{key}");
    }
}

#[test]
fn groups_and_line_breaks() {
    let files = [("a.txt", "k=v k=w\nk=x")];
    let mut h = replacing(r"(k)=(\w)", r"\2\n\1[\&]", &files);
    h.keys("Y");
    assert_eq!(h.text(), "v\nk[k=v] w\nk[k=w]\nx\nk[k=x]");
}

/// 尋ねている一致より前の置き換えに、後の一致が左右されない。
#[test]
fn matches_are_those_of_the_line_as_it_was() {
    let mut h = replacing(r"\bfoo", "x", &[("a.txt", "foo foofoo foo")]);
    h.keys("y y y");
    assert_eq!(h.text(), "x xfoo x");
}

#[test]
fn a_bad_replacement_can_be_corrected() {
    let mut h = searched("foo", &[("a.txt", "foo")]);
    h.keys("r").type_text(r"\1").keys("Enter");
    assert!(h.editor.prompt().is_some());
    h.keys("Backspace Backspace").type_text("ok").keys("Enter y");
    assert_eq!(text_of(&h, "a.txt"), "ok");
}

#[test]
fn what_cannot_be_replaced_is_counted() {
    let files = [("a.txt", "foo\nfoo 2"), ("b.txt", "foo"), ("c.txt", "foo"), ("d.txt", "foo")];
    let mut h = searched("foo", &files);
    h.write("a.txt", "new\nnew\nfoo 2");
    h.locked.insert(root().join("b.txt"));
    h.unreadable.insert(root().join("c.txt"));
    h.keys("r").type_text("z").keys("Enter Y");
    assert_eq!((text_of(&h, "a.txt").as_str(), text_of(&h, "d.txt").as_str()), ("new\nnew\nz 2", "z"));
    assert_eq!((text_of(&h, "b.txt").as_str(), text_of(&h, "c.txt").as_str()), ("(closed)", "(closed)"));
    let skipped = "(skipped 1 changed line, 1 read-only file, 1 unreadable file)";
    assert_eq!(h.message(), format!("Replaced 2 occurrences in 2 files {skipped}; 2 files not saved yet"));
}

#[test]
fn a_file_that_was_open_stays_open() {
    let mut h = searched("foo", &[("a.txt", "foo")]);
    h.open("a.txt", "gone");
    h.command("grep-query-replace").type_text("z").keys("Enter");
    assert_eq!(h.message(), "Replaced 0 occurrences in 0 files (skipped 1 changed line)");
    assert_eq!(text_of(&h, "a.txt"), "gone");
}

#[test]
fn keys_wait_while_a_file_opens() {
    let mut h = searched("foo", &[("a.txt", "foo"), ("b.txt", "foo")]);
    h.hold = true;
    h.keys("r").type_text("z").keys("Enter");
    assert!(h.editor.is_waiting());
    h.reply();
    h.keys("y y");
    assert_eq!((text_of(&h, "a.txt").as_str(), text_of(&h, "b.txt").as_str()), ("z", "z"));
}

#[test]
fn quitting_while_a_file_opens() {
    let mut h = searched("foo", &[("a.txt", "foo")]);
    h.hold = true;
    h.keys("r").type_text("z").keys("Enter");
    h.editor.stop_waiting();
    h.reply();
    assert_eq!(text_of(&h, "a.txt"), "(closed)");
    assert_eq!(h.message(), "Replaced 0 occurrences in 0 files");
}

#[test]
fn nothing_to_replace() {
    let mut h = Harness::new("|");
    h.command("grep-query-replace");
    assert_eq!(h.message(), "No grep results to replace");
    let mut h = searched("foo", &[("a.txt", "foo")]);
    h.keys("g r");
    assert!(h.message().starts_with("Wait for the search to finish"), "{}", h.message());
    let mut h = searched("foo", &[("a.txt", "foo")]);
    h.keys("C-x k Enter").command("grep-query-replace");
    assert_eq!(h.message(), "No grep results to replace");
}

#[test]
fn the_file_keys_mean_nothing_in_an_ordinary_replacement() {
    let mut h = Harness::new("|a a");
    h.execute("query-replace", &["a", "b"]);
    h.keys("N");
    assert_eq!(
        (h.text().as_str(), h.editor.is_searching()),
        ("aN a", false),
        "ほかのキーと同じに、終えて打つ"
    );
}

/// 空の一致も、行の頭や終わりに足す置き換えになる。
#[test]
fn empty_matches_add_to_the_lines() {
    let mut h = replacing("^", "> ", &[("a.txt", "x\ny")]);
    assert!(prompt(&h).contains("Query replacing (nothing) with >  in a.txt"), "{}", prompt(&h));
    h.keys("y y");
    assert_eq!(text_of(&h, "a.txt"), "> x\n> y");
    let mut h = replacing("$", ";", &[("a.txt", "x\ny")]);
    h.keys("n y");
    assert_eq!(text_of(&h, "a.txt"), "x\ny;");
    let mut h = replacing("b*", "-", &[("a.txt", "abbc")]);
    h.keys("!");
    assert_eq!(text_of(&h, "a.txt"), "-a-c-");
}

#[test]
fn a_file_that_is_gone_is_not_one_that_cannot_be_read() {
    let mut h = searched("foo", &[("a.txt", "foo"), ("b.txt", "foo")]);
    h.unreadable.insert(root().join("a.txt"));
    h.files.remove(&root().join("b.txt"));
    h.keys("r").type_text("z").keys("Enter");
    assert_eq!(h.message(), "Replaced 0 occurrences in 0 files (skipped 1 unreadable file, 1 missing file)");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 順にすべて `y` と答えるのも、一度に置き換えるのも、本文をただ置き換えるのと同じ。
    #[test]
    fn it_equals_replacing_the_text(
        content in "([ab ]{0,6}\n?){0,6}",
        to in "[abc]{0,3}",
        at_once in any::<bool>(),
    ) {
        let mut h = replacing("a", &to, &[("f.txt", &content)]);
        if at_once {
            h.keys("Y");
        } else {
            for _ in content.matches('a') {
                h.keys("y");
            }
        }
        prop_assert!(!h.editor.is_searching());
        let expected = if content.contains('a') { content.replace('a', &to) } else { "(closed)".into() };
        prop_assert_eq!(text_of(&h, "f.txt"), expected);
    }
}
