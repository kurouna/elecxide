//! 元: elecxzy `core/KillRing.test.ts`、`keybinds/EmacsCommands.test.ts` (kill / yank)、`utils/zapUtils.test.ts`

use editor::{KillRing, KillSide};
use settings::Settings;
use testkit::{Harness, check};

#[test]
fn the_ring_drops_duplicates_and_the_oldest() {
    let mut ring = KillRing::new(2);
    let texts = |ring: &KillRing| ring.iter().map(|k| k.text.clone()).collect::<Vec<_>>();
    ring.push("a");
    ring.push("a");
    ring.push("");
    assert_eq!(texts(&ring), ["a"]);
    ring.push("b\r\nc");
    ring.push("d");
    assert_eq!(texts(&ring), ["d", "b\nc"]);
    assert_eq!(ring.rotate().map(|k| k.text.as_str()), Some("b\nc"));
    assert_eq!(ring.rotate().map(|k| k.text.as_str()), Some("d"));
    ring.append("e", KillSide::After);
    ring.append("c", KillSide::Before);
    assert_eq!(ring.current().map(|k| k.text.as_str()), Some("cde"));
}

#[test]
fn killing_lines() {
    check("a|b\nc", "C-k", "a|\nc");
    check("a|\nc", "C-k", "a|c");
    check("|a\nb\nc", "C-u 2 C-k", "|c");
    check("a\nb|c", "C-u 0 C-k", "a\n|c");
    check("a\nb\nc|d", "C-u - 1 C-k", "a\n|d");
    assert_eq!(Harness::new("a|").keys("C-k").message(), "End of buffer");
}

#[test]
fn consecutive_kills_join() {
    check("|a\nb\nc", "C-k C-k C-k C-y", "a\nb|\nc");
    check("one two three|", "M-Backspace M-Backspace C-y", "one two three|");
    // 間に別のコマンドが入れば、別のキルになる
    check("|a b", "M-d C-f M-d C-y", " b|");
}

#[test]
fn killing_the_region() {
    check("a¦bc|d", "C-w", "a|d");
    let mut h = Harness::new("ab|");
    assert_eq!(h.keys("C-w").message(), "The mark is not set now, or the region is empty.");
    let mut h = Harness::with_settings(Settings { kill_region_dwim: true, ..Settings::default() });
    h.open("t", "one two|");
    assert_eq!(h.keys("C-w").state(), "one |");
}

#[test]
fn copying() {
    let mut h = Harness::new("¦ab|c");
    h.keys("M-w");
    assert_eq!(
        (h.state().as_str(), h.message(), h.host.clipboard.as_deref()),
        ("ab|c", "Copied to kill ring", Some("ab"))
    );
    let mut h = Harness::new("a|b\nc");
    h.keys("M-w");
    assert_eq!((h.message(), h.host.clipboard.as_deref()), ("Copied current line", Some("ab\n")));
}

#[test]
fn yanking() {
    let mut h = Harness::new("|");
    h.host.clipboard = Some("x\r\ny".into());
    h.keys("C-y");
    assert_eq!(h.state(), "x\ny|");
    h.keys("C-u C-y");
    assert_eq!(h.state(), "x\ny|x\ny");
    let mut h = Harness::new("|");
    h.host.clipboard = Some("ab".into());
    assert_eq!(h.keys("C-u 3 C-y").state(), "ababab|");
    assert_eq!(h.keys("C-u 1 0 0 1 C-y").message(), "Yank limited to 1000 repeats (requested 1001)");
}

#[test]
fn yank_pop_goes_back_through_the_ring() {
    let mut h = Harness::new("|a b c");
    h.keys("M-d C-d M-d C-d M-d");
    assert_eq!(h.text(), "");
    h.keys("C-y M-y");
    assert_eq!((h.state().as_str(), h.message()), ("b|", "Yank Pop"));
    assert_eq!(h.keys("M-y").state(), "a|");
    assert_eq!(h.keys("M-y").state(), "c|");
    assert_eq!(h.keys("C-a M-y").message(), "Previous command was not a yank");
}

#[test]
fn zapping() {
    check("|foo.bar.baz", "M-z .", "|bar.baz");
    check("|foo.bar.baz", "M-Z .", "|.bar.baz");
    check("|foo.bar.baz", "C-u 2 M-z .", "|baz");
    check("foo.bar|", "C-u - 1 M-z .", "foo|");
    check("foo.bar|", "C-u - 1 M-Z .", "foo.|");
    check("|これ。それ", "M-z 。", "|それ");
    // 手前までなら、隣の文字は数えない。続けて押すと、次のものへ進む
    check("|aXa", "M-Z a", "|a");
    check("bXb|", "C-u - 1 M-Z b", "b|");
    check("|a.b.c", "M-Z . M-Z .", "|.c");
    check("|👍🏽a👍🏽", "M-Z a", "|a👍🏽");
    assert_eq!(Harness::new("|abc").keys("M-Z a").message(), "Search failed: \"a\"");
    assert_eq!(Harness::new("|a").keys("M-z x").message(), "Search failed: \"x\"");
}

#[test]
fn killing_a_whole_line_and_a_sentence() {
    let mut h = Harness::new("a\nb|c\nd");
    h.command("kill-whole-line");
    assert_eq!(h.state(), "a\n|d");
    check("|一つ目。二つ目。", "M-k", "|二つ目。");
}

/// 元: elecxzy `utils/indentUtils.test.ts`
#[test]
fn killed_text_can_lose_its_indentation() {
    let mut h = Harness::with_settings(Settings { kill_ring_deindent: true, ..Settings::default() });
    h.open("a.txt", "if x:\n    |a\n      b\n¦");
    h.keys("M-w");
    assert_eq!(h.host.clipboard.as_deref(), Some("a\n  b\n"));
    h.open("b.txt", "|  a\n  b\n¦");
    h.keys("M-w");
    assert_eq!(h.host.clipboard.as_deref(), Some("  a\n  b\n"), "行頭からなら変えない");
}

/// 自分で入れたものを、ほかで写されたものとして積み直さない。
#[test]
fn an_older_kill_can_be_yanked_again() {
    let mut h = Harness::new("|a b");
    h.keys("M-d C-d M-d C-y M-y C-y");
    assert_eq!(h.text(), "aa");
    h.host.clipboard = Some("new".into());
    h.keys("C-y");
    assert_eq!(h.text(), "aanew");
}

/// 連動させない設定なら、どの貼り付けもクリップボードを見ない。
#[test]
fn nothing_reads_the_clipboard_when_it_is_off() {
    let mut h = Harness::with_settings(Settings { clipboard_integration: false, ..Settings::default() });
    h.open("t", "|kill z outside");
    h.host.clipboard = Some("outside".into());
    h.keys("M-d C-y C-s C-y Enter C-s");
    assert!(h.message().is_empty(), "{}", h.message());
    // 検索語は、切り取った `kill` のほう
    h.keys("C-s");
    assert!(h.editor.is_searching() && h.state().starts_with("kill| "), "{}", h.state());
}

/// 貼り付け直せないものに当たっても、前に貼り付けたものは消えない。
#[test]
fn yank_pop_keeps_the_text_when_the_next_kill_does_not_fit() {
    let mut h = Harness::new("|ab\ncd");
    h.keys("C-Space C-n C-f C-x r k M-d");
    // 行頭から遠すぎて、矩形の桁を数えられない所
    let long = "x".repeat(constants::display::COLUMN_SCAN_BYTES + 1);
    h.open("b.txt", &format!("{long}|"));
    let before = h.keys("C-y").text();
    assert!(before.len() > long.len());
    h.keys("M-y");
    assert!(h.message().starts_with("Too long"), "{}", h.message());
    assert!(h.text() == before);
    // 無かったことにした編集は、やり直しでも出てこない
    h.keys("M-_");
    assert!(h.text() == before, "{}", h.message());
}

#[test]
fn the_rest_of_a_line_is_copied_and_stays() {
    let mut h = Harness::new("one t|wo\nthree");
    h.keys("C-c C-k");
    assert_eq!(
        (h.state().as_str(), h.editor.kill_ring().iter().next().map(|k| k.text.as_str())),
        ("one t|wo\nthree", Some("wo"))
    );
}

/// `kill-line` で消えるものと、いつも同じものが写る。
#[test]
fn copying_a_line_takes_what_killing_it_would() {
    for (start, prefix) in [
        ("on|e\ntwo\nthree", ""),
        ("one|\ntwo", ""),
        ("o|ne\ntwo\nthree", "C-u 2 "),
        ("one\ntw|o", "C-u 0 "),
        ("one\ntw|o", "C-u - "),
    ] {
        let (mut copied, mut killed) = (Harness::new(start), Harness::new(start));
        copied.keys(&format!("{prefix}C-c C-k"));
        killed.keys(&format!("{prefix}C-k"));
        let newest = |h: &Harness| h.editor.kill_ring().iter().next().map(|k| k.text.clone());
        assert_eq!(copied.state(), start);
        assert_eq!(newest(&copied), newest(&killed), "{start} {prefix}");
        assert!(newest(&copied).is_some());
    }
    let mut h = Harness::new("a|");
    h.keys("C-c C-k");
    assert_eq!((h.message(), h.editor.kill_ring().iter().count()), ("End of buffer", 0));
}

/// 印を立てただけで `C-w` を打っても、手前の語は消えない。語を消すのは、選んでいないときだけ。
#[test]
fn an_empty_selection_is_not_an_order_to_kill_a_word() {
    for is_on in [false, true] {
        let mut h = Harness::with_settings(Settings { kill_region_dwim: is_on, ..Settings::default() });
        h.open("a.txt", "alpha beta|");
        h.keys("C-Space C-w");
        assert_eq!(h.text(), "alpha beta");
        assert_eq!(h.message(), "The mark is not set now, or the region is empty.");
        h.keys("C-g C-w");
        assert_eq!(h.text(), if is_on { "alpha " } else { "alpha beta" });
    }
}

/// 古いものを貼り付けた後に上限を縮めても、残っているものを指す。
#[test]
fn shrinking_the_ring_while_looking_back() {
    let mut h = Harness::new("¦a|b c d");
    h.keys("M-w C-e C-Space C-b C-b M-w C-e C-y M-y").execute("set-kill-ring-max", &["1"]);
    assert_eq!(h.state(), "ab c da|");
    assert_eq!(h.keys("C-y M-y").state(), "ab c da d|");
}

/// 大文字と小文字は別の字。元: elecxzy `utils/zapUtils.test.ts`
#[test]
fn zapping_tells_the_letter_case() {
    check("|aXbxc", "M-z x", "|c");
    check("|axbXc", "M-z X", "|c");
}
