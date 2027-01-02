use testkit::{Harness, root};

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

/// 片側だけを替えて比べ直しても、比べるために開いたものは、終わりに閉じる。
#[test]
fn a_side_used_again_is_closed_at_the_end() {
    let mut h = Harness::new("|test");
    for name in ["a.txt", "b.txt", "c.txt"] {
        h.write(name, name);
    }
    h.execute("diff", &[&path("a.txt"), &path("b.txt")]);
    h.execute("diff", &[&path("a.txt"), &path("c.txt")]);
    h.keys("q");
    let left: Vec<_> = h.editor.buffers().filter(|(_, b)| b.name.len() == 5).map(|(_, b)| &b.name).collect();
    assert_eq!(left, [""; 0]);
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
    assert_eq!(line(h.keys("n n g")), "<   gone.txt", "同じファイルに残る");
    h.keys("q");
    assert_eq!(names(&h), ["test.txt"]);
    assert_eq!(h.command("dir-diff-recompute").message(), "Not in a comparison");
}

/// Windows のほかでは、`//host` はこの PC の `/host` のこと。
#[cfg(windows)]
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

/// 比べている間にほかへ移ったら、結果は知らせるだけにする。
#[test]
fn a_late_list_does_not_take_the_screen() {
    let mut h = listed();
    h.open("b.txt", "|b");
    h.execute("switch-to-buffer", &["*Dir Diff*"]);
    h.write("old/came.txt", "y");
    h.hold = true;
    h.keys("g").execute("switch-to-buffer", &["b.txt"]);
    h.reply();
    assert_eq!(
        (names(&h).as_slice(), h.message()),
        (&["b.txt".to_owned()][..], "2 differ, 1 only in A, 0 only in B, 2 the same")
    );
    h.execute("switch-to-buffer", &["*Dir Diff*"]);
    assert_eq!(files(&h)[1], "=   came.txt", "一覧は新しくなっている");
}

/// 別のバッファを見ている間に比べ終わっても、そのカーソルを一覧のものとして読まない。
#[test]
fn a_late_list_keeps_its_own_cursor() {
    for in_another_pane in [false, true] {
        let mut h = listed();
        h.open("b.txt", "b\nb\nb\nb\nb\nb\nb\nb|");
        h.execute("switch-to-buffer", &["*Dir Diff*"]).keys("n n");
        assert_eq!(line(&h), "<   gone.txt");
        if in_another_pane {
            h.keys("C-x 2");
        }
        h.hold = true;
        h.keys("g").execute("switch-to-buffer", &["b.txt"]);
        h.reply();
        if in_another_pane {
            h.keys("C-x o");
        }
        h.execute("switch-to-buffer", &["*Dir Diff*"]);
        assert_eq!(line(&h), "<   gone.txt", "{in_another_pane}");
    }
}

/// 次に比べている間も失敗した後も、見えている一覧は前のもののまま使える。
#[test]
fn the_list_shown_stays_usable_while_others_are_compared() {
    let other = |h: &mut Harness| {
        h.write("else/a.txt", "3");
        h.hold = true;
        h.execute("diff", &[&path("old"), &path("else")]);
        // 何があるかの答え。比べた結果は、まだ来ない
        h.reply_once();
    };
    let mut h = listed();
    other(&mut h);
    h.keys("q");
    assert_ne!(names(&h), ["*Dir Diff*"], "{}", h.message());
    h.hold = false;
    let mut h = listed();
    other(&mut h);
    h.hold = false;
    h.keys("Enter");
    assert_eq!(texts(&h), ["1", "2"], "見えている一覧のフォルダのもの");
    let mut h = listed();
    other(&mut h);
    h.reply();
    assert_eq!(files(&h), ["!=  a.txt", "<   gone.txt", "<   same.txt", "<   sub/z.txt"]);
}

#[test]
fn moving_goes_back_and_stops_at_the_first() {
    let mut h = listed();
    h.keys("n n p");
    assert_eq!(line(&h), " >  came.txt");
    h.keys("p p p");
    assert_eq!(line(&h), "!=  a.txt");
}

/// 一覧の名前は `/` 区切りでも、開いたファイルのパスは、ほかから開いたときと同じ形。
#[test]
fn a_file_in_a_folder_is_opened_under_its_usual_name() {
    let mut h = listed();
    h.keys("M-> Enter");
    let all: Vec<_> = h.editor.buffers().filter_map(|(_, b)| b.path.clone()).collect();
    for side in ["old", "new"] {
        let path = root().join(side).join("sub").join("z.txt");
        assert!(all.iter().any(|p| p.as_os_str() == path.as_os_str()), "{all:?}");
    }
}
