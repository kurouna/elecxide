use constants::compare::MAX_BYTES;
use editor::{Bottom, Effect, Input};
use proptest::prelude::*;
use settings::Settings;
use testkit::{Harness, SIZES, root};

use super::{compared, cursors, label, names, path, shown, sides, texts};

const OLD: &str = "one\ntwo\nthree\nfour\nfive";
const NEW: &str = "one\nTwo\nthree\nfive\nsix\nseven";

#[test]
fn both_sides_are_lined_up() {
    let h = compared(OLD, NEW);
    let [a, b] = sides(&h);
    assert_eq!(shown(&a), [" one", "~two", " three", "-four", " five", ".", "."]);
    assert_eq!(shown(&b), [" one", "~Two", " three", ".", " five", "+six", "+seven"]);
    assert_eq!(h.message(), "3 differences (n / p to move, RET to edit, q to quit)");
    assert_eq!((cursors(&h), label(&h).as_str()), ([1, 1], "Diff 1/3"));
    let words: Vec<_> = a.rows[1].spans.iter().map(|(r, _)| &a.rows[1].text[r.clone()]).collect();
    assert_eq!(words, ["t"], "行の中の違い");
    assert!(b.is_active && a.signs > 0. && a.gutter == b.gutter);
}

#[test]
fn files_that_are_the_same_say_so() {
    let mut h = compared(OLD, OLD);
    assert_eq!(h.message(), "No differences (n / p to move, RET to edit, q to quit)");
    assert_eq!(h.keys("n").message(), "No differences");
    assert_eq!(h.keys("a").message(), "No difference here; n and p move to one");
}

/// 片側の履歴を再生しても、比較は続く。後から開いたバッファも閉じない。
#[test]
fn replaying_a_side_keeps_the_comparison() {
    let mut h = compared(OLD, NEW);
    h.keys("Enter").type_text("n").keys("C-x C-s");
    let (before, count) = (label(&h), h.editor.buffers().count());
    let tops = sides(&h).map(|w| w.scroll);
    h.command("playback-history");
    h.elapse();
    assert_eq!((label(&h), h.editor.buffers().count()), (before.clone(), count));
    h.keys("C-g");
    assert_eq!((label(&h), sides(&h).map(|w| w.scroll)), (before, tops));
    h.command("undo");
    assert_eq!(texts(&h)[1], NEW);
}

/// 比べる仕事が落ちたら、訳を見せて終える。同じものを頼み直しても、また落ちる。
#[test]
fn a_comparison_that_falls_over_is_not_asked_again() {
    let mut h = compared(OLD, NEW);
    h.hold = true;
    h.keys("Enter").type_text("n");
    let Some(Effect::Start(request, task)) = h.held.pop() else { panic!("not compared again") };
    h.answer_to(request, task.broken("it fell".into()), true);
    assert!(h.held.is_empty(), "{:?}", h.held);
    assert_eq!(h.message(), "Cannot compare: it fell");
    h.keys("C-f");
    assert!(h.held.is_empty(), "{:?}", h.held);
    assert_eq!((texts(&h)[0].as_str(), label(&h).as_str()), (OLD, ""), "2 つのファイルは、並べたまま");
}

/// 大きすぎるものは、裏の仕事を頼まずに断る。
#[test]
fn files_too_large_to_compare_are_refused() {
    let big = "x".repeat(MAX_BYTES + 1);
    for (a, b) in [(big.as_str(), "a"), ("a", big.as_str())] {
        let h = compared(a, b);
        assert_eq!((h.message(), label(&h).as_str()), ("Too large to compare", ""));
    }
    let h = compared(&big[1..], "a");
    assert_eq!(label(&h), "Diff 1/1", "ちょうどまでは比べる");
    // 比べている間に大きくなっても、同じ
    let mut h = compared("a", "b");
    h.keys("Enter");
    let _ = h.send(Input::Text(big));
    assert_eq!((h.message(), label(&h).as_str()), ("Too large to compare", ""));
}

#[test]
fn moving_stops_at_the_ends() {
    let mut h = compared(OLD, NEW);
    assert_eq!(cursors(h.keys("n")), [3, 3]);
    assert_eq!(
        (cursors(h.keys("n")), label(&h).as_str()),
        ([4, 4], "Diff 3/3"),
        "行の無い側は、すぐ後ろか最後の行"
    );
    assert_eq!(h.keys("n").message(), "No more differences");
    assert_eq!(cursors(h.keys("p")), [3, 3]);
    h.keys("p p");
    assert_eq!((h.message(), cursors(&h)), ("No previous differences", [1, 1]));
    assert_eq!(cursors(h.keys("M-< n")), [1, 1], "カーソルの所から数える");
    assert_eq!(cursors(h.keys("C-n C-n p")), [1, 1]);
}

#[test]
fn letters_are_keys_until_editing_starts() {
    let mut h = compared(OLD, NEW);
    assert!(!h.editor.accepts_text(), "IME を通さない");
    h.keys("x");
    assert_eq!((h.message(), texts(&h)[1].as_str()), ("Press RET to edit this pane", NEW));
    h.keys("Enter").type_text("n");
    assert_eq!(label(&h), "Diff 1/3 edit");
    assert!(texts(&h)[1].starts_with("one\nnTwo"));
    h.keys("C-c C-c n");
    assert_eq!(cursors(&h), [3, 3]);
}

#[test]
fn edits_are_compared_again() {
    let mut h = compared("one\ntwo", "one\ntwo");
    h.keys("Enter M->").type_text("!");
    assert_eq!(shown(&sides(&h)[0]), [" one", "~two"]);
    h.keys("Backspace");
    assert_eq!(shown(&sides(&h)[0]), [" one", " two"]);
}

#[test]
fn one_comparison_runs_at_a_time() {
    let mut h = compared("one\ntwo", "one\ntwo");
    h.keys("Enter M->");
    h.hold = true;
    h.type_text("abc");
    let is_compare = |e: &&Effect| format!("{e:?}").contains("Compare");
    assert_eq!(h.held.iter().filter(is_compare).count(), 1);
    h.keys("C-c C-c");
    assert_eq!(h.keys("a").message(), "Still comparing", "古い結果では写さない");
    h.reply();
    assert_eq!(shown(&sides(&h)[1]), [" one", "~twoabc"], "変わった後の本文で比べ直す");
}

#[test]
fn marks_follow_the_text_while_comparing_again() {
    let mut h = compared("a\nb\nc", "a\nX\nc");
    h.keys("Enter M-<");
    h.hold = true;
    h.keys("Enter");
    assert_eq!(shown(&sides(&h)[1]), [" ", " a", ".", "+X", " c"]);
}

#[test]
fn ignored_differences_disappear() {
    let mut h = compared("if (x)  {\nFoo\nend", "  if (x) {\nfoo\nEnd!");
    assert_eq!(label(&h), "Diff 1/1");
    assert_eq!(h.keys("w").message(), "Ignoring white space");
    assert_eq!(shown(&sides(&h)[0])[0], " if (x)  {");
    assert_eq!(h.keys("i").message(), "Ignoring case");
    assert_eq!(shown(&sides(&h)[0]), [" if (x)  {", " Foo", "~end"]);
    assert_eq!(h.keys("w").message(), "Comparing white space");
    assert_eq!(shown(&sides(&h)[0])[0], "~if (x)  {");
}

#[test]
fn a_difference_is_copied_and_undone_at_once() {
    let mut h = compared(OLD, NEW);
    h.keys("a");
    assert_eq!(h.message(), "Copied to the right");
    assert_eq!(texts(&h), [OLD, "one\ntwo\nthree\nfive\nsix\nseven"]);
    assert_eq!(cursors(h.keys("n")), [3, 3], "写した次の違いへ");
    h.keys("b");
    assert_eq!(texts(&h)[0], "one\ntwo\nthree\nfive");
    assert_eq!(h.keys("u").message(), "Undid the copy");
    assert_eq!(texts(&h)[0], OLD);
    assert_eq!(h.keys("u").message(), "Nothing was copied");
    h.keys("n n a");
    assert_eq!(texts(&h)[1], "one\ntwo\nthree\nfive", "相手に無い行を消す");
}

/// 選んでいた違いが、編集で無くなっている。
#[test]
fn an_edit_can_remove_the_chosen_difference() {
    let mut h = compared("\na\n", "a");
    h.keys("n Enter C-k C-c C-c a");
    assert_eq!(texts(&h)[1], texts(&h)[0], "{}", h.message());
}

#[test]
fn a_copy_is_not_undone_after_an_edit() {
    let mut h = compared(OLD, NEW);
    h.keys("a Enter").type_text("x").keys("Backspace C-c C-c u");
    assert_eq!(h.message(), "The text was edited after the copy; use undo there");
    assert_eq!(texts(&h)[1], "one\ntwo\nthree\nfive\nsix\nseven");
}

#[test]
fn nothing_is_copied_into_a_read_only_side() {
    let mut h = compared(OLD, NEW);
    h.keys("C-x C-q a");
    assert_eq!((h.message(), texts(&h)[1].as_str()), ("Buffer is read-only", NEW));
    assert_eq!(h.keys("Enter").message(), "Buffer is read-only");
    h.keys("b");
    assert_eq!(texts(&h)[0], "one\nTwo\nthree\nfour\nfive", "もう片方へは写せる");
}

#[test]
fn both_sides_are_saved() {
    let mut h = compared(OLD, NEW);
    assert_eq!(h.keys("s").message(), "(No changes need to be saved)");
    h.keys("a n b s");
    assert_eq!(h.disk("a.txt"), "one\ntwo\nthree\nfive");
    assert_eq!(h.disk("b.txt"), "one\ntwo\nthree\nfive\nsix\nseven");
}

#[test]
fn quitting_brings_the_panes_back() {
    let mut h = Harness::new("|test");
    h.keys("C-x 2");
    h.open("b.txt", "|b");
    h.write("a.txt", "a");
    let before = names(&h);
    h.execute("diff", &[&path("a.txt"), &path("b.txt")]);
    assert_eq!(names(&h), ["a.txt", "b.txt"]);
    h.keys("q");
    assert_eq!(names(&h), before);
    assert!(h.frame().windows.iter().all(|w| w.signs == 0. && w.rows.iter().all(|r| r.sign.is_none())));
    let open: Vec<_> = h.editor.buffers().map(|(_, b)| b.name.clone()).collect();
    assert!(
        !open.contains(&"a.txt".to_owned()) && open.contains(&"b.txt".to_owned()),
        "比べるために開いた分だけ閉じる: {open:?}"
    );
}

#[test]
fn an_edited_file_stays_open() {
    let mut h = compared(OLD, NEW);
    h.keys("a q");
    let open: Vec<_> = h.editor.buffers().map(|(_, b)| b.name.clone()).collect();
    assert!(open.contains(&"b.txt".to_owned()) && !open.contains(&"a.txt".to_owned()), "{open:?}");
}

/// 片方のペインで別のバッファを見たら、比べるのは終わり。印は残らない。
#[test]
fn showing_another_buffer_ends_it() {
    for keys in ["C-x k Enter", "C-x 1", "C-x 0"] {
        let mut h = compared(OLD, NEW);
        h.keys(keys);
        assert!(h.frame().windows.iter().all(|w| w.signs == 0.), "{keys}");
        assert_eq!(
            h.keys("M-x").type_text("diff-next-difference").keys("Enter").message(),
            "Not in a comparison",
            "{keys}"
        );
    }
}

/// 候補を試しに見せている間は、終わりにしない。
#[test]
fn looking_at_candidates_does_not_end_it() {
    let mut h = compared(OLD, NEW);
    h.keys("C-x b Down C-g n");
    assert_eq!(cursors(&h), [3, 3]);
}

#[test]
fn a_split_or_restored_pane_has_no_marks_of_its_own() {
    let mut h = compared(OLD, NEW);
    h.keys("C-x 2");
    let signs: Vec<_> = h.frame().windows.iter().map(|w| w.signs > 0.).collect();
    assert_eq!(signs.iter().filter(|s| **s).count(), 2, "{signs:?}");
    h.keys("q C-c Left");
    assert!(h.frame().windows.iter().all(|w| w.signs == 0. && w.rows.iter().all(|r| !r.is_inserted)));
}

#[test]
fn the_sides_scroll_together() {
    let lines =
        |skip: usize| -> String { (0..200).filter(|i| *i != skip).map(|i| format!("line {i}\n")).collect() };
    let mut h = compared(&lines(50), &lines(120));
    let _ = h.send(Input::Resize { width: 100., height: 22., line_height: 1., sizes: SIZES });
    let same_place = |h: &Harness| {
        let [a, b] = sides(h);
        for (x, y) in a.rows.iter().zip(&b.rows).filter(|(x, y)| !x.is_inserted && !y.is_inserted) {
            assert_eq!(x.text, y.text);
        }
        assert_eq!(a.hidden, b.hidden);
        a.rows[0].line
    };
    for keys in ["M->", "C-u 1 0 0 C-p", "M-<", "C-v C-v C-v", "n", "p"] {
        h.keys(keys);
        same_place(&h);
    }
    // 選んでいない側を送っても、もう片側が付いて来る
    h.keys("M-<");
    let left = sides(&h)[0].id;
    let _ = h.send(Input::Scroll { window: left, rows: 30.5 });
    assert!(same_place(&h) >= 30);
    h.keys("M->").keys("C-x o");
    let last = sides(&h);
    assert!(last[0].is_active && last[0].cursor.is_some(), "移った先でも同じ所を見ている");
    same_place(&h);
}

#[test]
fn a_whole_difference_is_brought_into_view() {
    let same: String = (0..100).map(|i| format!("{i}\n")).collect();
    let mut h = compared(&same, &format!("{same}new 1\nnew 2\nnew 3\nnew 4\nnew 5\n"));
    let _ = h.send(Input::Resize { width: 100., height: 22., line_height: 1., sizes: SIZES });
    h.keys("M-< n");
    let [a, b] = sides(&h);
    assert_eq!(b.rows.iter().filter(|r| r.sign.is_some()).count(), 5, "{:?}", shown(&b));
    assert_eq!(a.rows.iter().filter(|r| r.is_inserted).count(), 5);
}

#[test]
fn long_lines_are_not_wrapped() {
    let long = "x".repeat(500);
    let h = compared(&long, &format!("{long}y"));
    assert!(sides(&h).iter().all(|w| w.rows.len() == 1));
}

#[test]
fn a_new_file_is_compared_with_an_empty_one() {
    let mut h = compared("", "a\nb");
    let [a, b] = sides(&h);
    assert_eq!((shown(&a), shown(&b)), (vec![" ".into(), ".".into()], vec!["+a".into(), "+b".into()]));
    assert_eq!(texts(h.keys("b")), ["a\nb", "a\nb"]);
}

#[test]
fn what_cannot_be_compared_is_refused() {
    let mut h = Harness::new("|test");
    h.write("dir/x.txt", "");
    let mut told = |a: &str, b: &str| h.execute("diff", &[&path(a), &path(b)]).message().to_owned();
    assert_eq!(told("test.txt", "none.txt"), format!("No such file: {}", root().join("none.txt").display()));
    assert_eq!(told("test.txt", "dir"), "Compare two files or two folders");
    assert_eq!(told("test.txt", "test.txt"), "Both sides are the same buffer");
    assert_eq!(told("dir/x.txt", "dir/x.txt"), "Both sides are the same buffer");
    assert!(h.editor.buffers().all(|(_, b)| b.name != "x.txt"), "開きかけたものを残さない");
    assert_eq!(h.execute("diff-buffers", &["test.txt", "nope"]).message(), "No buffer named nope");
    assert_eq!(h.command("diff-next-difference").message(), "Not in a comparison");
}

#[test]
fn a_file_that_cannot_be_read_ends_it() {
    let mut h = Harness::new("|test");
    h.write("bad.txt", "");
    h.unreadable.insert(root().join("bad.txt"));
    h.execute("diff", &[&path("test.txt"), &path("bad.txt")]);
    assert!(h.message().starts_with("Cannot open"), "{}", h.message());
    assert!(h.frame().windows.iter().all(|w| w.signs == 0.));
}

#[test]
fn the_questions_start_from_this_file() {
    let mut h = Harness::new("|test");
    h.write("other.txt", "tent");
    h.command("diff");
    let ask = |h: &Harness| match h.frame().bottom {
        Bottom::Prompt { label, input, .. } => (label, input.text),
        Bottom::Echo(s) => panic!("{s}"),
    };
    assert_eq!(ask(&h).0, "Compare file or folder: ");
    assert!(ask(&h).1.ends_with("test.txt"));
    h.keys("Enter");
    assert_eq!(ask(&h).0, "Compare test.txt with: ");
    h.type_text("other.txt").keys("Enter");
    assert_eq!(names(&h), ["test.txt", "other.txt"]);
}

/// 保存した後に比べ直すと、ディスクの側も読み直す。
#[test]
fn comparing_again_reads_the_file_again() {
    let mut h = Harness::new("test|");
    h.type_text("ed").command("diff-buffer-with-file").command("diff-save").keys("g");
    assert_eq!(texts(&h), ["tested", "tested"]);
    h.write("test.txt", "other");
    h.keys("g");
    assert_eq!(texts(&h)[0], "other");
    h.remove("test.txt");
    h.keys("g");
    assert!(h.message().starts_with("Cannot read"), "{}", h.message());
    h.keys("q");
    assert_eq!(h.editor.buffers().filter(|(_, b)| b.name.contains("<disk>")).count(), 0);
}

/// 比べるために開いたファイルは、外の変更を取り込まない設定でも、比べ直せば読み直す。前から開いていたものは、そのまま。
#[test]
fn comparing_again_reads_what_was_opened_to_compare() {
    let mut h = Harness::with_settings(Settings { auto_revert_clean: false, ..Settings::default() });
    h.write("b.txt", "new");
    h.open("a.txt", "|old");
    h.execute("diff", &["a.txt", "b.txt"]);
    assert_eq!(texts(&h), ["old", "new"]);
    h.write("a.txt", "old 2");
    h.write("b.txt", "new 2");
    h.keys("g");
    assert_eq!(texts(&h), ["old", "new 2"]);
    h.remove("b.txt");
    h.keys("g");
    assert_eq!((texts(&h).concat().as_str(), h.message()), ("oldnew 2", "Cannot read the file again"));
    h.keys("Enter").type_text("x");
    h.write("b.txt", "new 3");
    h.command("diff-resume").keys("g");
    assert!(texts(&h)[1].contains('x'), "編集した側は、捨てない");
}

/// 写しの色は、元のバッファと同じ言語で付ける。
#[test]
fn a_copy_has_the_language_of_its_buffer() {
    let mut h = Harness::new("");
    h.open("a.rs", "fn a() {}|");
    h.execute("rename-visited-file", &["a.bak"]).command("diff-buffer-with-file");
    let languages: Vec<_> = h.editor.buffers().filter(|(_, b)| b.name.contains("a.bak")).collect();
    assert_eq!(languages.len(), 2);
    assert!(languages.iter().all(|(_, b)| b.language.name == "Rust"), "{languages:?}");
}

#[test]
fn a_buffer_is_compared_with_its_file() {
    let mut h = Harness::new("test|");
    h.type_text("ed").command("diff-buffer-with-file");
    assert_eq!(texts(&h), ["test", "tested"]);
    assert_eq!(names(&h), ["test.txt <disk>", "test.txt"]);
    assert_eq!(h.keys("b").message(), "Buffer is read-only", "ディスクの側は写し");
    h.keys("a");
    assert_eq!(texts(&h)[1], "test");
    h.keys("q");
    assert_eq!(names(&h), ["test.txt"]);
    assert_eq!(h.editor.buffers().filter(|(_, b)| b.name.contains("<disk>")).count(), 0);
}

#[test]
fn unsaved_buffers_are_compared() {
    let mut h = Harness::new("|test");
    h.open("b.txt", "|test");
    h.type_text("my ");
    h.execute("diff-buffers", &["test.txt", "b.txt"]);
    assert_eq!(texts(&h), ["test", "my test"]);
    assert_eq!(label(&h), "Diff 1/1");
}

/// 尋ねている間でも、比べているバッファは消えうる。
#[test]
fn removing_a_side_ends_it_even_while_asking() {
    for gone in ["a.txt", "b.txt"] {
        let mut h = compared(OLD, NEW);
        h.keys("M-x");
        h.editor.execute("kill-buffer", None, vec![gone.into()], &mut h.host);
        h.settle();
        let _ = h.frame();
        h.keys("C-g");
        assert!(h.frame().windows.iter().all(|w| w.signs == 0.), "{gone}");
        assert_eq!(h.command("diff-next-difference").message(), "Not in a comparison");
    }
}

#[test]
fn moving_along_a_line_leaves_the_other_side_alone() {
    let mut h = compared(OLD, NEW);
    h.keys("C-x o C-e C-Space C-n C-x o");
    let left = |h: &Harness| {
        let view = h.editor.windows().view(sides(h)[0].id).expect("view");
        (view.cursor(), view.is_mark_active())
    };
    let mut before = left(&h);
    before.1 = true;
    h.keys("C-f C-f Enter").type_text("xy").keys("C-b C-e");
    assert_eq!(left(&h), before, "選んだ所もカーソルも残る");
    h.keys("C-n");
    assert_ne!(left(&h), before, "行を移れば付いて行く");
}

/// 行のそろえ方が変わる編集では、比べ直した後にそろえる。
#[test]
fn an_edit_that_adds_lines_keeps_the_other_side_at_the_same_text() {
    let mut h = compared("one\ntwo\nthree", "one\ntwo\nthree");
    h.keys("Enter M-< Enter");
    assert_eq!((texts(&h)[1].as_str(), cursors(&h)), ("\none\ntwo\nthree", [0, 1]));
    let lines: String = (0..300).map(|i| format!("{i}\n")).collect();
    let mut h = compared(&lines, &lines);
    h.keys("Enter C-u 1 0 C-n").type_text("a\nb\nc\n");
    assert_eq!(cursors(&h), [10, 13]);
}

#[test]
fn only_the_last_request_is_answered() {
    let mut h = Harness::new("|test");
    for name in ["a.txt", "b.txt", "c.txt"] {
        h.write(name, name);
    }
    h.hold = true;
    h.execute("diff", &[&path("a.txt"), &path("b.txt")]);
    h.execute("diff", &[&path("a.txt"), &path("c.txt")]);
    let cancelled = h.effects.iter().filter(|e| matches!(e, Effect::Cancel(_))).count();
    assert_eq!(cancelled, 1);
    h.reply();
    assert_eq!(names(&h), ["a.txt", "c.txt"]);
}

/// 読んでいる間にほかを見たのなら、画面を取り上げない。
#[test]
fn a_late_answer_does_not_take_the_screen() {
    let mut h = Harness::new("te|st");
    h.open("b.txt", "|b");
    h.keys("C-x b").type_text("test.txt").keys("Enter");
    h.hold = true;
    h.command("diff-buffer-with-file").keys("C-x b").type_text("b.txt").keys("Enter");
    h.reply();
    assert_eq!(names(&h), ["b.txt"]);
    assert!(h.editor.buffers().all(|(_, b)| !b.name.contains("<disk>")));
}

/// `diff` は、比べるものを調べてから画面を組み替える。
#[test]
fn a_late_comparison_does_not_take_the_screen() {
    let moves: [fn(&mut Harness); 2] =
        [|h| _ = h.execute("switch-to-buffer", &["b.txt"]), |h| _ = h.keys("M-x")];
    for (i, leave) in moves.into_iter().enumerate() {
        let mut h = Harness::new("|test");
        h.open("b.txt", "|b");
        h.write("a.txt", "a");
        h.execute("switch-to-buffer", &["test.txt"]);
        h.hold = true;
        h.execute("diff", &[&path("a.txt"), &path("b.txt")]);
        leave(&mut h);
        h.reply();
        assert_eq!(names(&h).len(), 1, "{i}");
    }
}

const KEYS: &[&str] = &[
    "n",
    "p",
    "a",
    "b",
    "u",
    "w",
    "i",
    "g",
    "Enter",
    "C-c C-c",
    "x",
    "C-x o",
    "C-k",
    "C-y",
    "C-/",
    "M->",
    "M-<",
    "C-n",
    "C-v",
    "C-e",
    "Delete",
    "C-x 2",
    "C-x 0",
    "q",
    "C-c ArrowLeft",
];

proptest! {
    /// 何をしても、比べている間は左右の段がそろい、終われば印が残らない。
    #[test]
    fn random_keys_keep_the_sides_lined_up(
        a in "[ab\n]{0,60}",
        b in "[ab\n]{0,60}",
        keys in prop::collection::vec(0..KEYS.len(), 0..40),
    ) {
        let mut h = compared(&a, &b);
        let _ = h.send(Input::Resize { width: 100., height: 14., line_height: 1., sizes: SIZES });
        for k in keys {
            h.keys(KEYS[k]);
            let windows = h.frame().windows;
            let marked: Vec<_> = windows.iter().filter(|w| w.mode_line.comparison.is_some()).collect();
            prop_assert_eq!(windows.iter().filter(|w| w.signs > 0.).count(), marked.len(), "{}", KEYS[k]);
            let [a, b] = marked[..] else { continue };
            let is_empty = |w: &editor::WindowFrame| h.editor.buffer_of(w.buffer).expect("buffer").text().is_empty();
            // 空の本文の 1 行には、印が付かない
            if is_empty(a) || is_empty(b) {
                continue;
            }
            // 上下に分けたペインとは高さが違う
            for (x, y) in a.rows.iter().zip(&b.rows) {
                let is_changed = |r: &editor::Row| r.is_inserted || r.sign.is_some();
                prop_assert_eq!(is_changed(x), is_changed(y), "{}: {:?} {:?}", KEYS[k], shown(a), shown(b));
            }
        }
    }
}

/// 片方だけ書かれると、どちらが新しいのか分からなくなる。
#[test]
fn neither_side_is_saved_unless_both_can_be() {
    let mut h = compared(OLD, NEW);
    h.keys("a n b");
    let to = root().join("c.txt").display().to_string();
    h.hold = true;
    while h.editor.buffer().name != "b.txt" {
        h.keys("C-x o");
    }
    h.execute("rename-visited-file", &[&to]).command("diff-save");
    assert_eq!(h.message(), "Not saved: the file is being renamed");
    h.reply();
    assert_eq!(h.disk("a.txt"), OLD);
}

/// 変換している途中には、どの比べ方も画面を組み替えず、終われば出る。
#[test]
fn a_comparison_waits_for_the_end_of_a_conversion() {
    let asks: [fn(&mut Harness); 3] = [
        |h| _ = h.command("diff-buffer-with-file"),
        |h| {
            _ = h.execute(
                "diff",
                &[&root().join("a.txt").to_string_lossy(), &root().join("b.txt").to_string_lossy()],
            )
        },
        |h| {
            _ = h.execute(
                "diff",
                &[&root().join("one").to_string_lossy(), &root().join("two").to_string_lossy()],
            )
        },
    ];
    for (i, ask) in asks.into_iter().enumerate() {
        let mut h = Harness::new("|test");
        for name in ["a.txt", "b.txt", "one/x.txt", "two/y.txt"] {
            h.write(name, name);
        }
        let preedit =
            |text: &str| editor::Input::Preedit(editor::Preedit { text: text.into(), ..Default::default() });
        h.hold = true;
        ask(&mut h);
        let _ = h.send(preedit("にほん"));
        h.reply();
        assert_eq!(names(&h), ["test.txt"], "{i}");
        assert!(!h.message().contains("Not compared"), "{i}: {}", h.message());
        // OS の IME は、変換中の文字を消してから、確定した文字を渡す
        let _ = h.send(preedit(""));
        h.type_text("日本");
        assert_eq!(h.text(), "日本test", "{i}: 確定した文字は、元の本文に入る");
        h.hold = false;
        h.elapse();
        h.reply();
        assert_ne!(names(&h), ["test.txt"], "{i}: {}", h.message());
    }
}

/// 編集の記録は、古いものから捨てる。比べる前の画面も、そのつど追い付いていないと、別の文字の上に戻る。
#[test]
fn the_cursor_returns_to_its_letter_after_many_edits() {
    let mut h = Harness::default();
    h.write("a.txt", "one\nhere\n");
    h.write("b.txt", "one\nthere\n");
    h.execute("find-file", &[&path("a.txt")]).keys("C-n");
    h.execute("diff", &[&path("a.txt"), &path("b.txt")]);
    h.keys("C-x o Enter M-<");
    for _ in 0..constants::text::CHANGE_LOG_MAX_ENTRIES / 2 + 10 {
        h.type_text("a").keys("Backspace");
    }
    h.type_text("new ");
    h.command("diff-quit");
    assert_eq!(h.state(), "new one\n|here\n");
}

/// 比べるのを待つ間にサイドバーへ移っていたら、そこで打っている人から画面を奪わない。
#[test]
fn a_late_comparison_leaves_the_sidebar_alone() {
    for folders in [false, true] {
        let mut h = Harness::new("|test");
        ["a/x.txt", "b/x.txt"].iter().for_each(|name| h.write(name, name));
        h.hold = true;
        let [a, b] = if folders { ["a", "b"] } else { ["a/x.txt", "b/x.txt"] };
        h.execute("diff", &[&path(a), &path(b)]);
        h.command("toggle-workspace-sidebar");
        let before = (h.window(), names(&h));
        for _ in 0..4 {
            h.reply();
        }
        assert_eq!((h.window(), names(&h)), before, "{folders}");
    }
}
