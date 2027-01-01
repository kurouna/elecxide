//! 元: elecxzy `keybinds/{OccurCommands,AproposCommands}.test.ts`、`utils/results/navigate.test.ts`

use editor::{Edits, HostEvent, Input, Request};
use style::Face;
use testkit::Harness;

const SOURCE: &str = "foo\nbar\nFoo foo\n日本 foo|\nend";

fn occur(marked: &str, query: &str) -> Harness {
    let mut h = Harness::new(marked);
    h.keys("M-s o").type_text(query).keys("Enter");
    h
}

fn shown(h: &Harness) -> (&str, usize) {
    let text = h.editor.buffer().text();
    (&h.editor.buffer().name, text.line_of(h.editor.view().cursor()) + 1)
}

#[test]
fn matching_lines_are_listed_in_another_pane() {
    let h = occur(SOURCE, "foo");
    assert_eq!(h.text(), "1:foo\n3:Foo foo\n4:日本 foo");
    assert_eq!(h.message(), "4 matches for \"foo\" in buffer test.txt");
    assert_eq!((shown(&h), h.editor.windows().ids().len()), (("*Occur*", 1), 2));
    assert!(h.editor.buffer().read_only && !h.editor.buffer().is_modified());
    let frame = h.frame();
    let list = frame.windows.iter().find(|w| w.is_active).expect("active");
    assert!(list.rows[1].spans.contains(&(2..5, Face::Match)), "{:?}", list.rows[1].spans);
}

#[test]
fn nothing_found_opens_nothing() {
    let h = occur(SOURCE, "zzz");
    assert_eq!((h.message(), h.editor.windows().ids().len()), ("No matches for \"zzz\"", 1));
}

#[test]
fn enter_goes_to_the_match() {
    let mut h = occur(SOURCE, "foo");
    h.keys("C-n C-n Enter");
    assert_eq!((shown(&h), h.editor.windows().ids().len()), (("test.txt", 4), 2));
    assert_eq!(h.state(), "foo\nbar\nFoo foo\n日本 |foo\nend");
}

#[test]
fn showing_a_match_keeps_the_list_active() {
    let mut h = occur(SOURCE, "foo");
    let source = |h: &Harness| {
        let windows = h.editor.windows();
        let other = windows.ids().into_iter().find(|w| *w != windows.focus()).expect("other");
        let cursor = windows.view(other).expect("view").cursor();
        let (_, buffer) = h.editor.buffers().find(|(_, b)| b.name == "test.txt").expect("buffer");
        buffer.text().line_of(cursor) + 1
    };
    h.keys("n");
    assert_eq!((shown(&h), source(&h)), (("*Occur*", 1), 1), "最初の n は最初の一致");
    h.keys("n");
    assert_eq!((shown(&h), source(&h)), (("*Occur*", 2), 3));
    h.keys("M-n");
    assert_eq!((shown(&h), source(&h)), (("*Occur*", 3), 3), "カーソルだけ動く");
    h.keys("M-n");
    assert_eq!(h.message(), "No more matches");
    h.keys("p p p");
    assert_eq!((h.message(), source(&h)), ("Moved back before first match", 1));
    h.keys("C-n C-n C-o");
    assert_eq!((shown(&h), source(&h)), (("*Occur*", 3), 4), "カーソルの行を、隣で見せる");
}

#[test]
fn walking_the_matches_from_the_text() {
    let mut h = occur(SOURCE, "foo");
    h.keys("C-x o M-g n");
    assert_eq!(shown(&h), ("test.txt", 1));
    h.keys("C-x `");
    assert_eq!(shown(&h), ("test.txt", 3));
    h.keys("C-u 5 M-g n");
    assert_eq!((h.message(), shown(&h)), ("Moved past last match", ("test.txt", 3)));
    h.keys("M-g n M-g p M-g p");
    assert_eq!(shown(&h), ("test.txt", 1));
    h.keys("M-g n C-u M-g n");
    assert_eq!(shown(&h), ("test.txt", 1), "C-u は先頭から");
    h.keys("C-u 3 M-x").type_text("first-error").keys("Enter");
    assert_eq!(shown(&h), ("test.txt", 4));
}

#[test]
fn matches_follow_edits() {
    let mut h = occur(SOURCE, "foo");
    h.keys("C-x o M-< Enter Enter C-x o C-n Enter");
    assert_eq!(h.state(), "\n\nfoo\nbar\n|Foo foo\n日本 foo\nend");
}

#[test]
fn a_new_search_reuses_the_list_and_offers_the_last_words() {
    let mut h = occur(SOURCE, "foo");
    h.keys("C-x o M-s o");
    assert_eq!(h.editor.prompt().expect("prompt").1, "foo");
    h.keys("C-a C-k").type_text("bar").keys("Enter");
    assert_eq!(h.text(), "2:bar");
    assert_eq!(h.editor.buffers().filter(|(_, b)| b.name == "*Occur*").count(), 1);
    h.keys("M-s o");
    assert_eq!((h.message(), h.editor.prompt()), ("Not available in a list", None));
}

#[test]
fn the_source_may_be_gone() {
    let mut h = occur(SOURCE, "foo");
    h.keys("C-x k").type_text("test.txt").keys("Enter Enter");
    assert_eq!(h.message(), "The buffer no longer exists");
    h.keys("C-x k Enter").command("next-error");
    assert_eq!(h.message(), "No results to visit");
}

#[test]
fn leaving_a_list() {
    let mut h = occur(SOURCE, "foo");
    h.keys("q");
    assert_eq!((shown(&h).0, h.editor.windows().ids().len()), ("test.txt", 1));
    h.command("command-list").keys("C-x 1 q");
    assert_eq!(shown(&h).0, "test.txt");
}

#[test]
fn commands_are_found_by_words() {
    let mut h = Harness::new("b\na|");
    h.keys("M-h").type_text("whitespace trailing").keys("Enter");
    let text = h.text();
    assert!(text.starts_with("M-x  delete-trailing-whitespace"), "{text}");
    assert!(h.message().ends_with("commands matching \"whitespace trailing\""), "{}", h.message());
    let mut h = Harness::new("b\na|");
    h.keys("M-h").type_text("beginning-of-buffer").keys("Enter");
    assert!(h.text().starts_with("M-<, C-Home  beginning-of-buffer  "), "{}", h.text());
    h.keys("Enter");
    assert_eq!((shown(&h), h.state()), (("test.txt", 1), "|b\na".into()), "元のペインで動く");
    h.keys("M-h C-a C-k").type_text("zzzz").keys("Enter");
    assert_eq!(h.message(), "No command matches \"zzzz\"");
}

#[test]
fn a_command_from_the_list_can_ask() {
    let mut h = Harness::new("b\na|");
    h.keys("M-h").type_text("goto-line").keys("Enter Enter");
    assert_eq!(h.editor.prompt().expect("prompt").0, "Goto line: ");
    h.type_text("1").keys("Enter");
    assert_eq!(h.state(), "|b\na");
}

#[test]
fn buffers_are_listed_with_their_state() {
    let mut h = Harness::new("a\nb|");
    h.type_text("x");
    h.open("b.rs", "fn");
    h.keys("C-x C-b");
    let text = h.text();
    let lines: Vec<_> = text.lines().collect();
    assert!(lines[0].starts_with("CRM Buffer") && lines[1].starts_with("--- ------"), "{text}");
    assert!(lines[2].starts_with("    *scratch*"), "{text}");
    assert!(lines[3].starts_with(" *  test.txt"), "{text}");
    assert!(lines[4].starts_with(".   b.rs") && lines[4].contains("Rust"), "{text}");
    assert_eq!(shown(&h), ("*Buffer List*", 3), "見出しの下から");
    h.keys("n Enter");
    assert_eq!(shown(&h), ("test.txt", 2));
}

#[test]
fn a_list_written_to_a_file_becomes_text() {
    let mut h = occur("|one\ntwo\none more\n", "one");
    h.command("write-file").keys("C-a C-k").type_text("found.txt").keys("Enter");
    assert_eq!(h.editor.buffer().name, "found.txt");
    assert!(h.editor.accepts_text());
    h.keys("M-<").type_text("q");
    assert!(h.text().starts_with('q'), "一覧のキーは効かない");
}

/// 言語の分からない名前に書き出しても、一覧の色は残らない。
#[test]
fn a_list_written_under_an_unknown_name_has_no_colors() {
    let mut h = occur("|one\ntwo\none more\n", "one");
    let colors = |h: &Harness| {
        let window = h.frame().windows.into_iter().find(|w| w.is_active).expect("window");
        window.rows.iter().map(|r| r.spans.len()).sum::<usize>()
    };
    assert!(colors(&h) > 0);
    h.command("write-file").keys("C-a C-k").type_text("found.zzz").keys("Enter");
    assert_eq!((h.editor.buffer().name.as_str(), colors(&h)), ("found.zzz", 0));
}

#[test]
fn a_list_cannot_be_edited_or_block_quitting() {
    let mut h = occur(SOURCE, "foo");
    h.keys("x C-k");
    assert_eq!((h.message(), h.text().len()), ("Buffer is read-only", "1:foo\n3:Foo foo\n4:日本 foo".len()));
    h.keys("C-x C-c");
    assert!(h.has_quit());
}

#[test]
fn an_edit_from_outside_does_not_lose_the_match() {
    let mut h = occur("|a\nfoo", "foo");
    let (id, seq) = h
        .editor
        .buffers()
        .find(|(_, b)| b.name == "test.txt")
        .map(|(id, b)| (id, b.log().seq()))
        .expect("buffer");
    let edits = Edits { request: Request(0), buffer: id, seq, edits: vec![(0..0, "x\n".into())] };
    let _ = h.send(Input::Host(HostEvent::Edits(edits)));
    h.keys("Enter");
    assert_eq!(h.state(), "x\na\n|foo");
}

/// 名前に全角の文字があっても、後ろの列はそろう。
#[test]
fn the_columns_of_the_buffer_list_line_up() {
    let mut h = Harness::new("|a");
    h.open("日本語の名前.txt", "|b");
    h.keys("C-x C-b");
    let text = h.text();
    let sizes = text.lines().filter(|l| l.contains(".txt")).map(|line| {
        let name = line.find(".txt").expect("name") + 4;
        let size = name + line[name..].find(|c: char| c != ' ').expect("size");
        text::display_width(&line[..size], 1)
    });
    let sizes: Vec<_> = sizes.collect();
    assert_eq!(sizes.len(), 2, "{text}");
    assert_eq!(sizes[0], sizes[1], "{text}");
}
