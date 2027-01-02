//! 元: elecxzy `hooks/useBufferManager.*.test.ts`、`utils/bufferFileUtils.test.ts`、`keybinds/SaveSomeBuffersCommands.test.ts`

use editor::{Action, BorderId, Edge, Effect, HostEvent, Input, Preedit};
use settings::Settings;
use testkit::{Harness, root};

fn find_file(h: &mut Harness, name: &str) {
    h.keys("C-x C-f").type_text(name).keys("Enter");
}

#[test]
fn opening_twice_shows_the_same_buffer() {
    let mut h = Harness::new("a|bc");
    h.type_text("X");
    h.write("other.txt", "o");
    find_file(&mut h, "other.txt");
    find_file(&mut h, "test.txt");
    assert_eq!(h.state(), "aX|bc", "カーソルも元の所");
}

#[test]
fn a_missing_file_is_a_new_one() {
    let mut h = Harness::default();
    find_file(&mut h, "new.txt");
    assert_eq!(h.message(), "(New file)");
    h.type_text("a").keys("C-x C-s");
    assert_eq!((h.disk("new.txt"), h.editor.buffer().is_modified()), ("a", false));
    assert_eq!(h.message(), format!("Wrote {}", root().join("new.txt").display()));
}

#[test]
fn line_endings_are_kept() {
    let mut h = Harness::new("a\r\nb|");
    assert_eq!(h.text(), "a\nb");
    h.keys("Enter C-x C-s");
    assert_eq!(h.disk("test.txt"), "a\r\nb\r\n");
}

#[test]
fn saving_without_changes_does_nothing() {
    let mut h = Harness::new("a|");
    h.keys("C-x C-s");
    assert_eq!(h.message(), "(No changes need to be saved)");
}

#[test]
fn edits_made_while_saving_stay_unsaved() {
    let mut h = Harness::new("|");
    h.hold = true;
    h.type_text("a").keys("C-x C-s").type_text("b");
    h.reply();
    assert_eq!((h.disk("test.txt"), h.editor.buffer().is_modified()), ("a", true));
    h.keys("C-x C-s");
    assert_eq!((h.disk("test.txt"), h.editor.buffer().is_modified()), ("ab", false));
}

#[test]
fn saving_again_while_saving_writes_the_latest() {
    let mut h = Harness::new("|");
    h.hold = true;
    h.type_text("a").keys("C-x C-s").type_text("b").keys("C-x C-s");
    assert_eq!(h.held.len(), 1);
    h.reply();
    assert_eq!((h.disk("test.txt"), h.editor.buffer().is_modified()), ("ab", false));
}

#[test]
fn a_file_changed_on_disk_is_not_overwritten_silently() {
    let mut h = Harness::new("a|");
    h.write("test.txt", "outside");
    h.type_text("b").keys("C-x C-s");
    assert!(h.editor.prompt().is_some_and(|(label, _)| label.contains("changed on disk")));
    h.keys("n");
    assert_eq!((h.disk("test.txt"), h.editor.buffer().is_modified()), ("outside", true));
    h.keys("C-x C-s y");
    assert_eq!((h.disk("test.txt"), h.editor.buffer().is_modified()), ("ab", false));
}

#[test]
fn writing_to_another_name() {
    let mut h = Harness::new("a|");
    h.write("taken.rs", "x");
    h.keys("C-x C-w").type_text("taken.rs").keys("Enter n");
    assert_eq!(h.disk("taken.rs"), "x");
    h.keys("C-x C-w").type_text("taken.rs").keys("Enter y");
    assert_eq!((h.disk("taken.rs"), h.editor.buffer().name.as_str()), ("a", "taken.rs"));
    assert_eq!(h.editor.buffer().language.name, "Rust");
}

/// 元のファイルが読み取り専用でも、書けた写しは編集できる。
#[test]
fn a_copy_of_a_read_only_file_can_be_edited() {
    let mut h = Harness::default();
    h.locked.insert(root().join("fixed.txt"));
    h.open("fixed.txt", "a|");
    h.type_text("x");
    assert_eq!((h.text().as_str(), h.message()), ("a", "Buffer is read-only"));
    h.keys("C-x C-w").type_text("copy.txt").keys("Enter").type_text("b");
    assert_eq!(h.text(), "ab");
    // 同じ名前への保存は、使う人が決めた読み取り専用を外さない
    h.keys("C-x C-q C-x C-s").type_text("c");
    assert_eq!((h.text().as_str(), h.disk("copy.txt")), ("ab", "ab"));
    // 外で書き換えられて読み直しても、外さない
    h.write("copy.txt", "new");
    let _ = h.send(Input::Host(HostEvent::Activated(true)));
    h.type_text("c");
    assert_eq!(h.text(), "new");
}

#[test]
fn quitting_asks_about_changes() {
    let mut h = Harness::new("a|");
    h.keys("C-x C-c");
    assert!(h.has_quit());

    let mut h = Harness::new("a|");
    h.type_text("b").keys("C-x C-c C-g");
    assert!(!h.has_quit());
    h.keys("C-x C-c n");
    assert!(h.has_quit());
    assert_eq!(h.disk("test.txt"), "a");
}

/// 書くのは続け、終えるのだけをやめる。
#[test]
fn quitting_can_be_given_up_while_it_waits() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.hold = true;
    h.keys("C-x C-c y C-g");
    assert_eq!(h.message(), "Canceled");
    h.reply();
    assert!(!h.has_quit());
    assert_eq!(h.disk("test.txt"), "ab");
}

#[test]
fn quitting_waits_for_the_save() {
    let mut h = Harness::new("a|");
    h.hold = true;
    let _ = h.type_text("b").send(Input::Host(HostEvent::CloseRequested));
    h.keys("y");
    assert!(!h.has_quit());
    h.reply();
    assert!(h.has_quit());
    assert_eq!(h.disk("test.txt"), "ab");
}

#[test]
fn a_failed_save_stops_quitting() {
    let mut h = Harness::new("a|");
    h.write("test.txt", "outside");
    h.type_text("b").keys("C-x C-c y");
    assert!(!h.has_quit());
    h.keys("n");
    assert!(!h.has_quit());
}

#[test]
fn killing_a_modified_buffer_asks() {
    let mut h = Harness::new("a|");
    h.type_text("b").keys("C-x k Enter n");
    assert_eq!(h.text(), "ab");
    h.keys("C-x k Enter y");
    assert_eq!(h.editor.buffer().name, "*scratch*");
    h.keys("C-x k Enter");
    assert_eq!(h.editor.buffer().name, "*scratch*", "最後の 1 つを閉じたら、新しい *scratch* になる");
}

#[test]
fn switching_offers_the_other_buffer() {
    let mut h = Harness::new("1|");
    h.open("two.txt", "2|");
    h.keys("C-x b Enter");
    assert_eq!(h.text(), "1");
    h.keys("C-x b").type_text("two").keys("Enter");
    assert_eq!(h.text(), "2");
}

#[test]
fn the_same_name_in_another_folder_gets_a_number() {
    let mut h = Harness::new("1|");
    h.write("sub/test.txt", "2");
    h.editor.open(root().join("sub").join("test.txt"));
    h.command("recenter");
    assert_eq!(h.editor.buffer().name, "test.txt<2>");
}

#[test]
fn reverting_and_inserting() {
    let mut h = Harness::new("ab|c");
    h.type_text("X");
    h.write("test.txt", "new text");
    h.keys("C-x x g y");
    assert_eq!((h.state().as_str(), h.editor.buffer().is_modified()), ("new| text", false));
    h.write("part.txt", "P");
    h.keys("C-x i").type_text("part.txt").keys("Enter");
    assert_eq!(h.state(), "new|P text");
}

// --- 査読で見つかった誤り ---

#[test]
fn a_new_encoding_or_line_ending_needs_saving() {
    let mut h = Harness::new("a\nb|");
    h.keys("M-x").type_text("set-line-terminator").keys("Enter").type_text("CRLF").keys("Enter");
    assert!(h.editor.buffer().is_modified());
    h.keys("C-x C-s");
    assert_eq!(h.disk("test.txt"), "a\r\nb");
    assert!(!h.editor.buffer().is_modified());
    h.keys("M-x").type_text("set-encoding").keys("Enter").type_text("shift_jis").keys("Enter");
    assert!(h.editor.buffer().is_modified());
}

#[test]
fn an_encoding_chosen_while_saving_is_kept() {
    let mut h = Harness::new("a|");
    h.hold = true;
    h.type_text("b").keys("C-x C-s");
    h.keys("M-x").type_text("set-encoding").keys("Enter").type_text("shift_jis").keys("Enter");
    h.reply();
    assert_eq!(h.editor.buffer().encoding, "shift_jis");
    assert!(h.editor.buffer().is_modified());
}

#[test]
fn saving_right_after_write_file_goes_to_the_new_file() {
    let mut h = Harness::new("a|");
    h.hold = true;
    h.type_text("b").keys("C-x C-w").keys("C-a C-k").type_text("new.txt").keys("Enter");
    h.type_text("c").keys("C-x C-s");
    h.reply();
    assert_eq!((h.disk("test.txt"), h.disk("new.txt")), ("a", "abc"));
    assert_eq!(h.editor.buffer().name, "new.txt");
}

#[test]
fn mixed_line_endings_are_reported() {
    let mut h = Harness::new("|");
    h.write("mixed.txt", "a\r\nb\nc\r\n");
    find_file(&mut h, "mixed.txt");
    assert_eq!(h.message(), "Mixed line endings; saving will use CRLF everywhere");
}

/// 名前が `*` で始まる本物のファイルもある (Windows 以外)。
#[test]
fn a_file_named_with_stars_is_not_special() {
    let mut h = Harness::new("|");
    h.open("*memo*", "a|");
    h.type_text("b");
    assert!(h.editor.buffer().is_modified());
}

fn asks_to_overwrite(h: &Harness) -> bool {
    h.editor.prompt().is_some_and(|(label, _)| label.contains("overwrite"))
}

#[test]
fn a_question_waits_for_the_search_to_end() {
    for start in ["C-s", "M-%", "M-x"] {
        let mut h = Harness::new("a|");
        h.type_text("b");
        h.write("test.txt", "changed");
        h.hold = true;
        h.keys("C-x C-s").keys(start);
        h.reply();
        h.elapse();
        assert!(!asks_to_overwrite(&h), "{start}");
        h.keys("C-g");
        h.elapse();
        assert!(asks_to_overwrite(&h), "{start}");
        h.keys("y").reply();
        assert_eq!(h.disk("test.txt"), "ab", "{start}");
    }
}

/// 保存の返事は、次の文を打っている間に届くことがある。
#[test]
fn typing_on_does_not_answer_a_question() {
    let mut h = Harness::new("|");
    h.type_text("b");
    h.write("test.txt", "changed");
    h.hold = true;
    h.keys("C-x C-s").type_text(" ");
    h.reply();
    h.type_text("yes");
    assert_eq!((h.text().as_str(), h.disk("test.txt")), ("b yes", "changed"));
    h.elapse();
    assert!(asks_to_overwrite(&h));
}

/// 境目を引いても、文字を大きくしても、離れた所を読んだままにする。
#[test]
fn only_keys_and_changes_bring_the_cursor_back() {
    let mut h = Harness::new(&format!("|{}", "x\n".repeat(500)));
    let (window, buffer) = (h.window(), h.editor.view().buffer);
    let top = |h: &Harness| h.frame().windows[0].rows[0].line;
    let _ = h.send(Input::Scroll { window, rows: 200. });
    let zoom = Action::Command("text-scale-increase");
    for input in [
        Input::MoveTab { buffer, to: 0 },
        Input::ResetBorder { border: BorderId::Dock(Edge::Left) },
        Input::Preedit(Preedit::default()),
        Input::Press { window: None, action: zoom },
    ] {
        let shown = format!("{input:?}");
        let _ = h.send(input);
        assert_eq!(top(&h), 200, "{shown}");
    }
    h.keys("C-f");
    assert_eq!(top(&h), 0);
}

/// 元: elecxzy `utils/bufferFileUtils.test.ts`
#[test]
fn the_visited_file_can_be_renamed() {
    let mut h = Harness::new("a|");
    h.type_text("b").command("rename-visited-file");
    let path = root().join("test.txt").display().to_string();
    assert_eq!(h.editor.prompt(), Some(("Rename visited file to: ", path)));
    h.keys("C-a C-k").type_text("new.rs").keys("Enter");
    assert_eq!(h.message(), format!("Renamed to {}", root().join("new.rs").display()));
    assert_eq!((h.disk("new.rs"), h.disk("test.txt")), ("a", "(none)"));
    let buffer = h.editor.buffer();
    assert_eq!((buffer.name.as_str(), buffer.language.name, buffer.is_modified()), ("new.rs", "Rust", true));
    h.keys("C-x C-s");
    assert_eq!(h.disk("new.rs"), "ab");
}

/// 名前から言葉が分からなければ、今のまま。分かれば、それに替わる。
#[test]
fn a_name_that_tells_nothing_keeps_the_language() {
    for (name, expected) in [("a.bak", "Rust"), ("a", "Rust"), ("a.txt", "Text"), ("a.py", "Python")] {
        let mut h = Harness::new("");
        h.open("a.rs", "fn|");
        h.execute("write-file", &[&root().join(name).to_string_lossy()]);
        assert_eq!((h.editor.buffer().name.as_str(), h.editor.buffer().language.name), (name, expected));
    }
}

#[test]
fn renaming_never_replaces_another_file() {
    let mut h = Harness::new("a|");
    h.write("other.txt", "keep");
    h.command("rename-visited-file").keys("C-a C-k").type_text("other.txt").keys("Enter");
    assert!(h.message().starts_with("File already exists"), "{}", h.message());
    assert_eq!((h.disk("other.txt"), h.disk("test.txt")), ("keep", "a"));
    h.open("other.txt", "keep");
    h.command("rename-visited-file").keys("C-a C-k").type_text("test.txt").keys("Enter");
    assert!(h.message().starts_with("Another buffer is visiting"), "{}", h.message());
    h.command("scratch-buffer").command("rename-visited-file");
    assert_eq!((h.message(), h.editor.prompt()), ("Buffer is not visiting a file", None));
}

#[test]
fn saving_waits_until_the_name_is_settled() {
    let mut h = Harness::new("a|");
    h.type_text("b").hold = true;
    h.command("rename-visited-file").keys("C-a C-k").type_text("new.txt").keys("Enter C-x C-s");
    assert_eq!(h.message(), "Not saved: the file is being renamed");
    h.reply();
    h.keys("C-x C-s");
    assert_eq!((h.disk("new.txt"), h.disk("test.txt")), ("ab", "(none)"));
}

#[test]
fn another_buffer_goes_in_at_point() {
    let mut h = Harness::new("1\n2\n");
    h.open("b.txt", "a|b");
    h.keys("C-x x i");
    assert_eq!(h.editor.prompt().expect("prompt").0, "Insert buffer (default test.txt): ");
    h.keys("Enter");
    assert_eq!(h.state(), "a|1\n2\nb");
    h.keys("C-x C-x");
    assert_eq!(h.state(), "a¦1\n2\n|b");
}

#[test]
fn scratch_comes_back() {
    let mut h = Harness::new("|");
    h.command("scratch-buffer").type_text("x").keys("C-x k Enter");
    assert!(h.editor.buffers().all(|(_, b)| b.name != "*scratch*"));
    h.command("scratch-buffer");
    assert_eq!((h.editor.buffer().name.as_str(), h.text()), ("*scratch*", String::new()));
}

#[test]
fn typing_while_the_last_save_runs_stops_quitting() {
    let mut h = Harness::new("a|");
    h.hold = true;
    h.type_text("b").keys("C-x C-c y").type_text("LOST");
    h.reply();
    assert!(!h.has_quit());
    assert_eq!(h.message(), "Not exiting: test.txt has unsaved changes");
    h.hold = false;
    h.keys("C-x C-c y");
    assert!(h.has_quit());
    assert_eq!(h.disk("test.txt"), "abLOST");
}

#[test]
fn only_the_discarded_changes_may_be_lost() {
    let discard_during_a_save = || {
        let mut h = Harness::new("a|");
        h.hold = true;
        h.type_text("b").keys("C-x C-s").type_text("c").keys("C-x C-c n");
        assert!(!h.has_quit());
        h
    };
    let mut h = discard_during_a_save();
    h.reply();
    assert!(h.has_quit());

    let mut h = discard_during_a_save();
    h.type_text("d");
    h.reply();
    assert!(!h.has_quit());
}

/// 1 つでも保存できなければ、どれも保存しない。
#[test]
fn saving_everything_starts_only_when_everything_can_be_saved() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.open("renamed.txt", "c|");
    h.type_text("d").hold = true;
    h.command("rename-visited-file").keys("C-a C-k").type_text("new.txt").keys("Enter");
    h.command("save-some-buffers").keys("y");
    assert_eq!(h.message(), "Not saved: the file is being renamed");
    h.reply();
    assert_eq!((h.disk("test.txt"), h.disk("new.txt")), ("a", "c"));
    h.hold = false;
    h.command("save-some-buffers").keys("y");
    assert_eq!((h.disk("test.txt"), h.disk("new.txt")), ("ab", "cd"));
}

#[test]
fn quitting_while_renaming_never_drops_the_text() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.hold = true;
    h.command("rename-visited-file").keys("C-a C-k").type_text("new.txt").keys("Enter C-x C-c y");
    assert_eq!(h.message(), "Not saved: the file is being renamed");
    h.reply();
    assert!(!h.has_quit());
    h.hold = false;
    h.keys("C-x C-c y");
    assert!(h.has_quit());
    assert_eq!(h.disk("new.txt"), "ab");
}

/// 読み直しは編集の 1 つなので、戻せて、見ている所も動かない。
#[test]
fn reverting_changes_only_what_differs() {
    let body: String = (0..200).map(|n| format!("line {n}\n")).collect();
    let mut h = Harness::new(&format!("{body}|"));
    h.keys("C-x 2 M-< C-u 1 0 0 C-n C-l");
    let top = |h: &Harness| h.frame().windows[1].rows[0].text.clone();
    let (cursor, before) = (h.state(), top(&h));
    h.write("test.txt", &format!("first\n{body}last\n"));
    h.keys("C-x x g");
    if h.editor.prompt().is_some() {
        h.keys("y");
    }
    assert!(h.text().starts_with("first\n") && h.text().ends_with("last\n"));
    assert!(!h.editor.buffer().is_modified());
    assert_eq!(h.frame().windows[1].rows[0].text, before, "もう一方のペインも動かない");
    h.keys("C-/");
    assert_eq!(h.state(), cursor);
    assert!(h.editor.buffer().is_modified(), "戻せば、ディスクとは違う");
}

/// 待つのをやめたら、後から届いた内容にしない。
#[test]
fn reverting_can_be_quit() {
    let mut h = Harness::new("a|");
    h.write("test.txt", "b");
    h.hold = true;
    h.keys("C-x x g");
    assert!(h.editor.is_waiting());
    h.editor.stop_waiting();
    h.reply();
    assert_eq!((h.text().as_str(), h.editor.is_waiting()), ("a", false));
}

/// 待つ間にバッファが消えても、待ち続けない。
#[test]
fn reverting_a_closed_buffer_ends() {
    let mut h = Harness::new("a|");
    h.hold = true;
    h.keys("C-x x g");
    h.execute("kill-buffer", &["test.txt"]);
    h.reply();
    assert!(!h.editor.is_waiting());
}

#[test]
fn reverting_says_why_it_failed() {
    let mut h = Harness::new("a|");
    h.files.clear();
    h.keys("C-x x g");
    assert!(h.message().starts_with("File not found: "), "{}", h.message());
    assert!(!h.editor.is_waiting());
}

#[test]
fn undo_of_all_buffers_stays_within_the_limit() {
    let mut h = Harness::new("|");
    let big = "x".repeat(constants::editing::UNDO_MAX_BYTES / 3 * 2);
    h.type_text("old");
    let _ = h.send(Input::Text(big.clone()));
    h.open("two.txt", "|");
    h.type_text("new");
    let _ = h.send(Input::Text(big));
    assert_eq!(h.editor.buffer().undo_steps(), 2, "今のバッファは戻せる");
    h.keys("C-x b Enter");
    assert_eq!(h.editor.buffer().undo_steps(), 0, "しばらく使っていない方から忘れる");
}

/// 戻しただけで使っていないバッファの、やり直す分も忘れる。
#[test]
fn what_can_be_redone_counts_toward_the_limit() {
    let mut h = Harness::new("|");
    let big = "x".repeat(constants::editing::UNDO_MAX_BYTES / 3 * 2);
    let _ = h.send(Input::Text(big.clone()));
    h.keys("C-/");
    assert_eq!(h.text(), "");
    h.open("two.txt", "|");
    let _ = h.send(Input::Text(big));
    h.keys("C-x b Enter M-_");
    assert_eq!(h.text(), "", "やり直せない");
    h.type_text("a").keys("C-/");
    assert_eq!(h.text(), "", "履歴は壊れていない");
}

/// 渡され方が違っても、同じファイルは 1 つのバッファになり、同じ書き方で見せる。
#[test]
fn a_path_is_written_one_way() {
    let mut h = Harness::new("|test");
    h.open("a.txt", "a|");
    let window = h.window();
    let odd = std::path::PathBuf::from(format!("{}/x/../a.txt", root().display()));
    let _ = h.send(Input::Drop { window: Some(window), paths: vec![odd] });
    assert_eq!(h.editor.buffer().path, Some(root().join("a.txt")));
    assert_eq!(h.editor.buffers().filter(|(_, b)| b.name.starts_with("a.txt")).count(), 1);
}

/// 答えを待つ間にバッファが無くなれば、もう尋ねない。
#[test]
fn a_question_about_a_killed_buffer_is_dropped() {
    for answered_first in [true, false] {
        let mut h = Harness::new("a|");
        h.type_text("b");
        h.write("test.txt", "changed");
        h.hold = true;
        h.keys("C-x C-s").type_text("c");
        if answered_first {
            h.reply();
        }
        h.keys("C-x k Enter y");
        assert_ne!(h.editor.buffer().name, "test.txt");
        h.reply();
        h.elapse();
        assert!(!asks_to_overwrite(&h), "{answered_first}");
        assert_eq!(h.disk("test.txt"), "changed");
    }
}

/// 尋ねるまでの間に名前を変えれば、新しい名前のほうに書く。
#[test]
fn a_question_follows_the_new_name() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.write("test.txt", "changed");
    h.hold = true;
    h.keys("C-x C-s").type_text("c").reply();
    h.execute("rename-visited-file", &[&root().join("new.txt").to_string_lossy()]).reply();
    h.elapse();
    assert!(asks_to_overwrite(&h));
    h.keys("y").reply();
    assert_eq!((h.disk("new.txt"), h.editor.buffer().name.as_str()), ("abc", "new.txt"));
}

#[test]
fn a_file_can_be_opened_only_to_read() {
    let mut h = Harness::new("|");
    h.write("b.txt", "bee");
    let path = root().join("b.txt");
    h.execute("find-file-read-only", &[&path.to_string_lossy()]);
    assert!(h.editor.buffer().read_only);
    h.type_text("x");
    assert_eq!((h.text().as_str(), h.message()), ("bee", "Buffer is read-only"));
}

/// 読み終えるまでに移っても、頼んだバッファの、頼んだ所に入る。
#[test]
fn a_file_goes_in_where_it_was_asked_for() {
    let part = root().join("part.txt").display().to_string();
    let mut h = Harness::new("ab|c");
    h.write("part.txt", "P");
    h.hold = true;
    h.execute("insert-file", &[&part]);
    h.command("scratch-buffer");
    h.reply();
    assert!(!h.text().contains('P'), "{}", h.text());
    h.execute("switch-to-buffer", &["test.txt"]);
    assert_eq!(h.text(), "abPc");

    let mut h = Harness::new("ab|c");
    h.write("part.txt", "P");
    h.hold = true;
    h.execute("insert-file", &[&part]).command("read-only-mode");
    h.reply();
    assert_eq!((h.message(), h.text().as_str()), ("Buffer is read-only", "abc"));

    let mut h = Harness::new("ab|c");
    h.write("part.txt", "P");
    h.hold = true;
    h.execute("insert-file", &[&part]).execute("kill-buffer", &["test.txt"]);
    h.reply();
    assert_eq!(h.message(), "The buffer is gone");
}

/// 別の名前で書いている途中に、すべて保存しても、前のファイルには書かない。
#[test]
fn saving_everything_follows_a_new_name() {
    let mut h = Harness::new("a|");
    h.type_text("b").hold = true;
    h.keys("C-x C-w").type_text("new.txt").keys("Enter").type_text("c");
    h.command("save-some-buffers").keys("y");
    h.reply();
    assert_eq!((h.disk("test.txt"), h.disk("new.txt")), ("a", "abc"));
}

/// 名前を変えた先を、もう別のバッファが開いているなら断る。同じファイルのバッファが 2 つになると、片方がもう片方を消す。
#[test]
fn a_folder_does_not_take_the_name_of_an_open_file() {
    let at = |path: &str| root().join(path).to_string_lossy().into_owned();
    let mut h = Harness::new("|");
    h.write("from/a.txt", "a");
    h.write("from/b.txt", "b");
    for path in ["from/a.txt", "to/a.txt"] {
        h.execute("find-file", &[&at(path)]);
    }
    h.command("toggle-workspace-sidebar");
    h.execute("dired", &[&at("from")]);
    h.keys("R C-a C-k").type_text(&at("to")).keys("Enter");
    assert!(h.message().starts_with("Another buffer is visiting "), "{}", h.message());
    assert!(!h.effects.iter().any(|e| matches!(e, Effect::Rename { .. })));

    // 重ならないなら、付いて行く
    h.execute("switch-to-buffer", &["from/b.txt"]);
    h.keys("C-c w");
    h.execute("dired", &[&at("from")]);
    h.keys("R C-a C-k").type_text(&at("other")).keys("Enter");
    assert!(h.message().starts_with("Renamed to "), "{}", h.message());
}

/// あるフォルダの中へ移すときも同じ。
#[test]
fn a_file_is_not_moved_onto_an_open_one() {
    let mut h = Harness::new("a|");
    h.write("to/b.txt", "b");
    let to = root().join("to");
    h.execute("find-file", &[&to.join("test.txt").to_string_lossy()]);
    h.execute("switch-to-buffer", &["test.txt"]);
    if h.text().is_empty() {
        panic!("{}", h.message());
    }
    h.execute("rename-visited-file", &[&to.to_string_lossy()]);
    assert!(h.message().starts_with("Another buffer is visiting "), "{}", h.message());
}

/// `from` の中の `inside` を開いてから、`from` を `to` に変える。
fn move_folder(h: &mut Harness, inside: &str, to: &str) -> String {
    let at = |path: &str| root().join(path).to_string_lossy().into_owned();
    h.write(&format!("from/{inside}"), "mine");
    h.execute("find-file", &[&at(&format!("from/{inside}"))]);
    h.command("toggle-workspace-sidebar");
    h.execute("dired", &[&at("from")]);
    h.keys("R C-a C-k").type_text(&at(to)).keys("Enter");
    h.message().to_owned()
}

/// あるフォルダへ移すと、その中に入る。中の同じ名前のものとは重ならない。
#[test]
fn a_folder_goes_into_another_with_files_of_the_same_name() {
    let mut h = Harness::new("|");
    h.open("to/mod.rs", "|theirs");
    let said = move_folder(&mut h, "mod.rs", "to");
    assert!(said.starts_with("Renamed to "), "{said}");
    assert_eq!((h.disk("to/mod.rs"), h.disk("to/from/mod.rs")), ("theirs", "mine"));

    // 入った先で重なるなら断る。まだ保存していないものでも
    let mut h = Harness::new("|");
    h.open("to/mod.rs", "|theirs");
    h.execute("find-file", &[&root().join("to/from/sub/a.txt").to_string_lossy()]);
    let said = move_folder(&mut h, "sub/a.txt", "to");
    assert!(said.starts_with("Another buffer is visiting ") && said.contains("a.txt"), "{said}");
}

/// 大文字と小文字だけを変えるなら、自分のファイルとは重ならない。
#[test]
fn a_folder_may_change_its_case() {
    let mut h = Harness::new("|");
    let said = move_folder(&mut h, "sub/a.txt", "FROM");
    assert!(said.starts_with("Renamed to "), "{said}");
    assert_eq!(h.disk("FROM/sub/a.txt"), "mine");
}

/// 読み終えるまでによそを見ていても、差し込んだ所を見せる。
#[test]
fn what_was_inserted_is_shown() {
    let mut h = Harness::new(&format!("a|b\n{}", "line\n".repeat(300)));
    h.write("part.txt", "PART");
    h.hold = true;
    h.execute("insert-file", &[&root().join("part.txt").to_string_lossy()]).keys("M->");
    let sees = |h: &Harness| h.frame().windows[0].rows.iter().any(|r| r.text.contains("PART"));
    assert!(!sees(&h));
    h.reply();
    assert!(h.state().starts_with("a|PARTb"), "カーソルも、そこへ移る");
    assert!(sees(&h));
}

/// 変換中の文字を、問いの答えにしない。
#[test]
fn the_question_of_overwriting_waits_for_the_composition() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.write("test.txt", "other");
    h.hold = true;
    h.keys("C-x C-s");
    let preedit = |text: &str| Input::Preedit(editor::Preedit { text: text.into(), ..Default::default() });
    let _ = h.send(preedit("か"));
    h.reply();
    h.elapse();
    h.elapse();
    assert!(h.editor.prompt().is_none());
    let _ = h.send(preedit(""));
    assert!(h.editor.prompt().is_none(), "続きを打つかもしれない");
    h.elapse();
    assert!(h.editor.prompt().is_some_and(|(label, _)| label.contains("changed on disk")));
}

/// 大文字と小文字の対だけを、同じ名前とみなす。片道だけの対をそう扱うと、信頼したものと別のフォルダまで信頼する。
#[test]
fn only_pairs_of_cases_are_the_same_name() {
    for (a, b) in [("Repo", "rEPO"), ("ÄÖ", "äö"), ("Дом", "дом"), ("é", "É"), ("日本", "日本")]
    {
        assert!(editor::is_same_ignoring_case(a, b) && editor::is_same_ignoring_case(b, a), "{a} {b}");
    }
    for (a, b) in
        [("\u{212A}ey", "key"), ("\u{17F}rc", "src"), ("ı", "i"), ("İ", "i"), ("ß", "ss"), ("a", "ab")]
    {
        assert!(!editor::is_same_ignoring_case(a, b) && !editor::is_same_ignoring_case(b, a), "{a} {b}");
    }
}

/// Windows で `memo:1.txt` を作ると、`memo` という空のファイルの陰に隠れ、どこからも見えなくなる。
#[cfg(windows)]
#[test]
fn a_name_that_cannot_be_used_is_refused_wherever_it_is_typed() {
    for name in [
        "memo:1.txt",
        "what?.txt",
        "a*b",
        "a|b",
        "a<b",
        "a\"b",
        "nul",
        "COM1",
        "end.",
        "nul.txt",
        "CON.rs",
        "com1.log",
        "lpt9.tar.gz",
        "nul .txt",
        "COM¹",
        "conin$",
        "CONOUT$",
    ] {
        for command in ["write-file", "rename-visited-file"] {
            let mut h = Harness::new("a|");
            let files = h.files.len();
            h.command(command).keys("C-a C-k").type_text(name).keys("Enter");
            let (_, typed) = h.editor.prompt().unwrap_or_else(|| panic!("{command} {name}: {}", h.message()));
            assert_eq!(typed, name, "{command}: 打った名前は残る");
            let bottom = format!("{:?}", h.frame().bottom);
            assert!(bottom.contains("Invalid file name: "), "{command} {name}: {bottom}");
            assert_eq!(h.files.len(), files);
        }
        let mut h = Harness::new("a|");
        h.keys("C-x C-f").type_text(name).keys("Enter");
        assert!(h.message().starts_with("Invalid file name: "), "{name}: {}", h.message());
        assert!(h.editor.buffers().all(|(_, b)| b.name != name), "{name}");
    }
    for name in [
        "a b.txt",
        ".env",
        "日本.txt",
        "null.txt",
        "com10",
        "com0",
        "com",
        "a.b.c",
        "a.nul",
        ".con",
        "config.rs",
        "con-1.txt",
    ] {
        let mut h = Harness::new("a|");
        h.keys("C-x C-f").type_text(name).keys("Enter");
        assert_eq!(h.editor.buffer().name, name);
    }
}

/// 途中のフォルダは、もうあるもの。Windows 11 では、拡張子のある `aux.d` は、ふつうのフォルダ。
#[cfg(windows)]
#[test]
fn a_file_is_made_in_a_folder_that_looks_like_a_device() {
    for (path, is_made) in
        [("aux.d/new.txt", true), ("aux/new.txt", false), ("a/con.txt", false), ("a?/b", false)]
    {
        let mut h = Harness::new("a|");
        h.keys("C-x C-w C-a C-k").type_text(path).keys("Enter");
        assert_eq!(h.files.keys().any(|p| p.ends_with(path)), is_made, "{path}: {}", h.message());
    }
}

/// 大文字と小文字を区別しない OS では、自分のファイルを違う書き方で書いても、ほかのファイルへの上書きではない。
#[test]
fn a_file_is_its_own_in_any_case() {
    for ignores in [true, false] {
        let mut h = Harness::with_environment(Settings::default(), |env| env.ignore_path_case = ignores);
        h.open("a.txt", "x|");
        h.command("read-only-mode");
        h.hold = true;
        h.execute("write-file", &[&root().join("A.txt").to_string_lossy()]);
        let guard = h.held.iter().find_map(|e| match e {
            editor::Effect::Save(_, save) => Some(save.guard),
            _ => None,
        });
        assert_eq!(matches!(guard, Some(editor::SaveGuard::Unchanged(_))), ignores, "{guard:?}");
        h.reply();
        assert_eq!(h.editor.buffer().read_only, ignores, "同じファイルなら、読み取り専用のまま");
        assert_eq!(h.editor.buffer().name, "A.txt");
    }
}
