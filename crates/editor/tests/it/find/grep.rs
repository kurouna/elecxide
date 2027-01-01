//! 元: elecxzy `keybinds/{GrepCommands,ProjectCommands}.test.ts`、`utils/grep/format.test.ts`

use editor::{
    Effect, FileList, FileMatches, GrepQuery, HostEvent, Input, MatchedLine, Outcome, Reply, Request,
    SearchEnd, SearchSummary, Task,
};
use style::Face;
use testkit::{Harness, root};

fn grep_task(h: &Harness) -> (Request, GrepQuery) {
    let last = h.effects.iter().rev().find_map(|e| match e {
        Effect::Start(request, Task::Grep(query)) => Some((*request, query.clone())),
        _ => None,
    });
    last.expect("grep")
}

fn event(h: &mut Harness, event: HostEvent) {
    let _ = h.send(Input::Host(event));
}

fn reply(request: Request, done: bool, reply: Reply) -> HostEvent {
    HostEvent::Reply { request, reply, done }
}

fn file(name: &str, lines: &[(usize, &str)]) -> FileMatches {
    let lines = lines.iter().map(|(line, text)| MatchedLine {
        line: *line,
        text: (*text).into(),
        is_cut: false,
        found: text.match_indices("foo").map(|(i, s)| i..i + s.len()).collect(),
    });
    let path = root().join(name);
    FileMatches { path, name: name.into(), encoding: "utf-8".into(), lines: lines.collect() }
}

/// `a.txt` と `b.txt` の一致が届いたところ。
fn searched() -> (Harness, Request) {
    let mut h = Harness::new("foo|");
    h.write("a.txt", "x\nthe foo\nfoo");
    h.write("b.txt", "foo");
    h.command("grep").keys("Enter Enter Enter");
    let (request, _) = grep_task(&h);
    event(&mut h, reply(request, false, Reply::Matches(vec![file("a.txt", &[(1, "the foo"), (2, "foo")])])));
    event(&mut h, reply(request, false, Reply::Matches(vec![file("b.txt", &[(0, "foo")])])));
    (h, request)
}

fn shown(h: &Harness) -> (&str, usize) {
    let text = h.editor.buffer().text();
    (&h.editor.buffer().name, text.line_of(h.editor.view().cursor()) + 1)
}

#[test]
fn asking_with_good_guesses() {
    let mut h = Harness::new("let some_name| = 1;");
    h.command("grep");
    assert_eq!(h.editor.prompt(), Some(("Search for: ", "some_name".into())));
    h.keys("Enter");
    assert_eq!(
        h.editor.prompt(),
        Some(("Search for \"some_name\" in files matching wildcard: ", "*.txt".into()))
    );
    h.keys("Enter");
    assert_eq!(h.editor.prompt().expect("prompt").0, "In directory: ");
    h.keys("Enter");
    let (_, query) = grep_task(&h);
    let expected = GrepQuery {
        pattern: "some_name".into(),
        literal: false,
        case_sensitive: false,
        files: "*.txt".into(),
        dir: root(),
    };
    assert_eq!(query, expected);
    assert!(h.text().ends_with("\n\ngrep \"some_name\" (*.txt, regexp, ignoring case)"), "{}", h.text());
}

#[test]
fn a_bad_regexp_is_refused_but_any_string_is_fine() {
    let mut h = Harness::new("|");
    h.command("grep").type_text("(").keys("Enter");
    assert_eq!(h.editor.prompt().expect("prompt").1, "(");
    h.keys("C-g C-u M-x").type_text("grep").keys("Enter").type_text("(").keys("Enter Enter Enter");
    assert!(grep_task(&h).1.literal);
}

#[test]
fn modified_files_are_offered_to_be_saved() {
    let mut h = Harness::new("foo|");
    h.type_text("d").command("grep").keys("Enter Enter Enter");
    assert_eq!(h.editor.prompt().expect("prompt").0, "Save test.txt? (y or n) ");
    h.keys("y");
    assert_eq!(h.disk("test.txt"), "food");
    let _ = grep_task(&h);
}

#[test]
fn matches_are_listed_as_they_come() {
    let (mut h, request) = searched();
    let text = h.text();
    let rows: Vec<_> = text.lines().skip(3).collect();
    assert_eq!(rows, ["a.txt:2:the foo", "a.txt:3:foo", "b.txt:1:foo"]);
    let frame = h.frame();
    let list = frame.windows.iter().find(|w| w.is_active).expect("list");
    assert!(list.rows[5].spans.contains(&(8..11, Face::Match)), "{:?}", list.rows[5]);
    let is_title = |row: &editor::Row| row.spans.iter().any(|(_, f)| *f == Face::Heading);
    let titles: Vec<_> = list.rows.iter().map(is_title).collect();
    assert_eq!(titles, [false, false, true, false, false, false], "見出しの色が後の行へ延びない");
    let summary = SearchSummary { matches: 3, files: 2, binary: 1, ..SearchSummary::default() };
    event(&mut h, reply(request, true, Reply::Searched(summary)));
    assert_eq!(h.message(), "Grep finished with 3 matches found");
    assert!(h.text().ends_with("\n\nGrep finished with 3 matches found (2 files, 1 binary file skipped)"));
}

/// 探さなかったものと、途中でやめたことを、最後の行で言う。
#[test]
fn what_was_passed_over_is_told() {
    let summary =
        |end| SearchSummary { end, matches: 1, files: 1, binary: 2, too_large: 3, links: 1, unreadable: 4 };
    let passed = " (1 file, 2 binary files skipped, 3 too large, 1 link not followed, 4 unreadable)";
    for (end, told) in [
        (SearchEnd::Finished, "Grep finished with 1 match found"),
        (SearchEnd::Limit, "Grep stopped at the limit with 1 match"),
        (SearchEnd::Failed("bad".into()), "Grep exited abnormally: bad"),
    ] {
        let (mut h, request) = searched();
        event(&mut h, reply(request, true, Reply::Searched(summary(end))));
        assert_eq!(h.message(), told);
        assert!(h.text().ends_with(&format!("{told}{passed}")), "{}", h.text());
    }
}

#[test]
fn enter_opens_the_file_at_the_match() {
    let (mut h, _) = searched();
    h.keys("M-n Enter");
    assert_eq!(h.state(), "x\nthe |foo\nfoo");
    assert_eq!(h.editor.windows().ids().len(), 2);
    h.keys("C-x ` C-x `");
    assert_eq!((shown(&h), h.state()), (("b.txt", 1), "|foo".into()));
    h.keys("C-x `");
    assert_eq!(h.message(), "Moved past last match");
}

/// 探した後に上の行が増減していても、同じ行へ行く。見つからなければ、そう伝えて元の行番号へ行く。
#[test]
fn a_match_is_found_again_after_the_text_has_moved() {
    for (now, place, is_lost) in [
        ("1\n2\n3\nx\nthe foo\nfoo", (5, 4), false),
        ("the foo\nfoo", (1, 4), false),
        // 一致のあった行が書き換わった
        ("x\na new line\nfoo", (2, 4), true),
        ("x", (1, 1), true),
    ] {
        let (mut h, _) = searched();
        h.write("a.txt", now);
        h.keys("M-n Enter");
        let text = h.editor.buffer().text();
        let at = text.line_col(h.editor.view().cursor());
        assert_eq!(
            (h.editor.buffer().name.as_str(), at.line + 1, at.col),
            ("a.txt", place.0, place.1),
            "{now:?}"
        );
        assert_eq!(
            h.message() == "The line has changed since it was listed",
            is_lost,
            "{now:?} {}",
            h.message()
        );
    }
}

/// 消えたファイルの行へ行こうとして、空の新しいファイルを作らない。
#[test]
fn a_match_in_a_deleted_file_opens_nothing() {
    let (mut h, _) = searched();
    h.remove("a.txt");
    h.keys("M-n Enter");
    assert!(h.message().starts_with("File not found: "), "{}", h.message());
    assert_eq!(h.editor.buffer().name, "*grep*");
    assert!(h.editor.buffers().all(|(_, b)| b.name != "a.txt"));
}

#[test]
fn showing_keeps_the_list_active_while_files_open() {
    let (mut h, _) = searched();
    h.hold = true;
    h.keys("n n");
    h.reply();
    assert_eq!(shown(&h), ("*grep*", 5));
    let windows = h.editor.windows();
    let other = windows.ids().into_iter().find(|w| *w != windows.focus()).expect("other");
    assert_eq!(windows.view(other).expect("view").cursor(), "x\nthe foo\n".len());
}

#[test]
fn moving_by_files() {
    let (mut h, _) = searched();
    h.keys("Tab }");
    assert_eq!(shown(&h).1, 6);
    h.keys("{");
    assert_eq!(shown(&h).1, 5);
    h.keys("{");
    assert_eq!((h.message(), shown(&h).1), ("No more matches", 5));
}

#[test]
fn an_older_search_is_stopped_and_ignored() {
    let (mut h, old) = searched();
    h.keys("g");
    let (new, _) = grep_task(&h);
    assert!(new != old && h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == old)));
    event(&mut h, reply(old, false, Reply::Matches(vec![file("a.txt", &[(0, "foo")])])));
    assert_eq!(h.text().lines().count(), 3);
    h.keys("k");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == new)));
    event(
        &mut h,
        reply(new, true, Reply::Searched(SearchSummary { end: SearchEnd::Killed, ..Default::default() })),
    );
    assert_eq!(h.message(), "Grep killed");
    h.keys("k");
    assert_eq!(h.message(), "No grep process running");
}

#[test]
fn closing_the_list_stops_the_search() {
    let (mut h, request) = searched();
    h.keys("C-x k Enter");
    event(&mut h, reply(request, false, Reply::Matches(vec![file("a.txt", &[(0, "foo")])])));
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == request)));
}

// --- プロジェクトのファイル ---

fn list_task(h: &Harness) -> Request {
    let last = h.effects.iter().rev().find_map(|e| match e {
        Effect::Start(request, Task::ListFiles { .. }) => Some(*request),
        _ => None,
    });
    last.expect("list")
}

fn files(names: &[&str]) -> FileList {
    FileList { root: root(), files: names.iter().map(|&n| n.to_owned()).collect(), is_cut: false }
}

#[test]
fn project_files_can_be_picked_as_they_come() {
    let mut h = Harness::new("|");
    h.write("src/view.rs", "v");
    h.keys("C-x p f").type_text("rs");
    let request = list_task(&h);
    event(&mut h, reply(request, false, Reply::Files(files(&["README.md", "src/main.rs"]))));
    event(&mut h, reply(request, true, Reply::Files(files(&["src/view.rs"]))));
    h.type_text(" vi").keys("Enter");
    assert_eq!(h.text(), "v");
}

#[test]
fn a_choice_stays_when_more_files_come() {
    let mut h = Harness::new("|");
    h.write("b", "B");
    h.keys("C-x p f");
    let request = list_task(&h);
    event(&mut h, reply(request, false, Reply::Files(files(&["a", "b"]))));
    h.keys("C-n");
    event(&mut h, reply(request, true, Reply::Files(files(&["c"]))));
    h.keys("Enter");
    assert_eq!(h.text(), "B");
}

#[test]
fn quitting_stops_the_listing() {
    let mut h = Harness::new("|");
    h.keys("C-x p f");
    let request = list_task(&h);
    h.keys("C-g");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == request)));
}

#[test]
fn moving_in_the_list_before_the_first_match() {
    let (mut h, _) = searched();
    h.keys("M-p");
    assert_eq!((h.message(), shown(&h).1), ("No more matches", 1));
    h.keys("}");
    assert_eq!(shown(&h).1, 4);
    h.keys("M-< C-u 2 M-n");
    assert_eq!(shown(&h).1, 5);
    h.keys("M-> M-p");
    assert_eq!(shown(&h).1, 5);
}

#[test]
fn network_folders_are_not_searched() {
    let mut h = Harness::new("|");
    let args = ["x", "", r"\\server\share"].map(String::from).to_vec();
    let outcome = h.editor.execute("grep", None, args, &mut h.host);
    assert_eq!(outcome, Outcome::Failed("Network folders are not listed".into()));
}

#[test]
fn rgrep_is_the_same_search() {
    let mut h = Harness::new("foo|");
    h.command("rgrep").keys("Enter Enter Enter");
    let (_, query) = grep_task(&h);
    let mut h = Harness::new("foo|");
    h.command("grep").keys("Enter Enter Enter");
    assert_eq!(format!("{query:?}"), format!("{:?}", grep_task(&h).1));
}
