use testkit::Harness;

use super::{names, path, texts};

fn listed() -> Harness {
    let mut h = Harness::new("|test");
    for (name, content) in [
        ("old/a.txt", "1"),
        ("old/gone.txt", "x"),
        ("old/same.txt", "s"),
        ("old/sub/z.txt", "z"),
        ("new/a.txt", "2"),
        ("new/came.txt", "y"),
        ("new/same.txt", "s"),
        ("new/sub/z.txt", "Z"),
    ] {
        h.write(name, content);
    }
    h.execute("diff", &[&path("old"), &path("new")]);
    h
}

fn files(h: &Harness) -> Vec<String> {
    h.text().lines().skip(4).map(str::to_owned).collect()
}

fn line(h: &Harness) -> String {
    let text = h.editor.buffer().text();
    text.line(text.line_of(h.editor.view().cursor())).into_owned()
}

#[test]
fn every_file_is_marked() {
    let h = listed();
    assert_eq!(h.message(), "2 differ, 1 only in A, 1 only in B, 1 the same");
    assert_eq!(files(&h), ["!=  a.txt", " >  came.txt", "<   gone.txt", "=   same.txt", "!=  sub/z.txt"]);
    assert_eq!(line(&h), "!=  a.txt");
}

#[test]
fn same_files_can_be_hidden() {
    let mut h = listed();
    h.keys("n n");
    h.keys("=");
    assert_eq!(files(&h), ["!=  a.txt", " >  came.txt", "<   gone.txt", "!=  sub/z.txt"]);
    assert_eq!(line(&h), "<   gone.txt", "同じファイルに残る");
    h.keys("=");
    assert_eq!(files(&h).len(), 5);
}

#[test]
fn a_file_is_opened_and_left() {
    let mut h = listed();
    h.keys("Enter");
    assert_eq!(
        (names(&h).as_slice(), texts(&h)),
        (&["a.txt".to_owned(), "a.txt<2>".to_owned()][..], ["1".into(), "2".into()])
    );
    assert!(h.message().ends_with("N / P for the next file, q to go back)"), "{}", h.message());
    h.keys("N");
    assert_eq!(texts(&h), ["", "y"], "片方にだけあるファイル");
    h.keys("N N");
    assert_eq!(texts(&h), ["z", "Z"], "同じファイルは飛ばす");
    assert_eq!(h.keys("N").message(), "No more differing files");
    h.keys("P q");
    assert_eq!(line(&h), "<   gone.txt", "見ていたファイルの行に戻る");
    let open: Vec<_> = h.editor.buffers().map(|(_, b)| b.name.clone()).collect();
    assert_eq!(open.len(), 3, "見たファイルを溜めない: {open:?}");
}

#[test]
fn folders_are_compared_again() {
    let mut h = listed();
    h.keys("n");
    h.write("old/came.txt", "y");
    h.keys("g");
    assert_eq!(files(&h)[1], "=   came.txt");
    assert_eq!(line(&h), "!=  a.txt", "消えた項目の代わりは先頭");
    h.keys("q");
    assert_eq!(names(&h), ["test.txt"]);
    assert_eq!(h.command("dir-diff-recompute").message(), "Not in a comparison");
}

#[test]
fn network_folders_are_refused() {
    let mut h = Harness::new("|test");
    h.write("//host/share/dir/a.txt", "");
    h.execute("diff", &["//host/share/dir", "//host/share/dir"]);
    assert_eq!(h.message(), "Network folders are not compared");
}

#[test]
fn closing_the_list_stops_comparing_again() {
    let mut h = listed();
    h.hold = true;
    h.keys("g q");
    assert!(h.effects.iter().any(|e| matches!(e, editor::Effect::Cancel(_))), "{:?}", h.effects);
    h.reply();
    assert_eq!(names(&h), ["test.txt"]);
}
