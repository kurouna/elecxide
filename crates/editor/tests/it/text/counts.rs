//! 前置引数を付けたときの動き。数を受けるコマンドを足したら、ここに行を足す。
//!
//! 元: elecxzy `keybinds/{prefixArg,commands.integration}.test.ts`

use testkit::Harness;

#[test]
fn a_count_repeats_and_a_negative_one_turns_back() {
    for (before, keys, after) in [
        // 動く
        ("|a b", "C-u 1 0 0 C-f", "a b|"),
        ("ab|cd", "C-u - C-f", "a|bcd"),
        ("ab|cd", "C-u - C-b", "abc|d"),
        ("a\nb\n|c\nd", "C-u - C-n", "a\n|b\nc\nd"),
        ("a\n|b\nc", "C-u - C-p", "a\nb\n|c"),
        ("one two| three", "C-u - M-f", "one |two three"),
        ("one |two three", "C-u - M-b", "one two| three"),
        ("a\nb\n|c\nd", "C-u 2 C-a", "a\nb\nc\n|d"),
        ("a\n|b\nc\nd", "C-u 2 C-e", "a\nb\nc|\nd"),
        ("a\n|b\nc\nd", "C-u 0 C-e", "a|\nb\nc\nd"),
        ("|a. B. C.", "C-u 2 M-e", "a. B.| C."),
        ("a. B. C.|", "C-u 2 M-a", "a. |B. C."),
        ("1\n2\n3\n|4\n5\n6", "C-u 2 C-v", "1\n2\n3\n4\n5\n|6"),
        ("1\n2\n3\n|4\n5\n6", "C-u - 2 C-v", "1\n|2\n3\n4\n5\n6"),
        ("1\n2\n3\n|4\n5\n6", "C-u - 2 M-v", "1\n2\n3\n4\n5\n|6"),
        ("1\n2\n3\n4\n5\n6\n7\n8\n9\n|0", "C-u 3 M-<", "1\n2\n3\n|4\n5\n6\n7\n8\n9\n0"),
        ("|1\n2\n3\n4\n5\n6\n7\n8\n9\n0", "C-u 3 M->", "1\n2\n3\n4\n5\n6\n7\n8\n|9\n0"),
        // 行の長さが違っても、文字の量で数える
        ("|1\n2\n3\n4\naaaaaaaaaaaaaaaaaaaa\n5", "C-u 5 M-<", "1\n2\n3\n4\naaaaaaaaaaaaaaaaaaaa\n|5"),
        ("1\n2\n3|", "C-u 0 M-<", "1\n|2\n3"),
        ("1\n|2\n3", "C-u 0 M->", "1\n2\n3|"),
        // Emacs も elecxzy も、数があれば、着いた行の次の行の頭へ行く。0 と負の数でも
        ("1\n2\n|3", "C-u - M-<", "1\n|2\n3"),
        ("1\n2\n|3", "C-u - M->", "1\n2\n3|"),
        ("1\n2\n|3", "C-u 1 0 M->", "1\n|2\n3"),
        ("1\n2\n|3", "C-u M-<", "|1\n2\n3"),
        // 消す
        ("ab|cd", "C-u - C-d", "a|cd"),
        ("ab|cd", "C-u - Backspace", "ab|d"),
        ("one two| three", "C-u - M-d", "one | three"),
        ("one |two three", "C-u - M-Backspace", "one | three"),
        ("a\nb\n|c\nd", "C-u - C-k", "a\n|c\nd"),
        ("a. B. |C.", "C-u - M-k", "a. |C."),
        ("a. |B. C. D.", "C-u 2 M-k", "a. | D."),
        ("a.b.c|", "C-u - M-z .", "a.b|"),
        // 入れ替える、変える
        ("ab|cdef", "C-u 3 C-t", "acdeb|f"),
        ("one| two three four", "C-u 2 M-t", "two three one| four"),
        ("a\nb|\nc\nd\ne", "C-u 2 C-x C-t", "b\nc\na\n|d\ne"),
        ("|ab cd ef", "C-u 2 M-u", "AB CD| ef"),
        ("ab cd| ef", "C-u - M-u", "ab CD| ef"),
        ("ab cd| ef", "C-u - M-c", "ab Cd| ef"),
        // 入れる
        ("a|b", "C-u 0 a", "a|b"),
        ("a|b", "C-u - a", "a|b"),
        ("a|b", "C-u 3 C-o", "a|\n\n\nb"),
        ("|one two three", "M-d C-f M-d C-e C-u C-y", "  three|two"),
        ("|one two three", "M-d C-f M-d C-e C-u 2 C-y", "  threetwotwo|"),
    ] {
        assert_eq!(Harness::new(before).keys(keys).state(), after, "{before:?} {keys}");
    }
    let mut h = Harness::default();
    h.open("a.rs", "a|\nb\nc");
    assert_eq!(h.keys("C-u 2 C-x C-;").state(), "// a\n// b\n|c");
}

/// 切り取り、コピー、貼り付けの、もう 1 つのキー。上書きモードでも、切り替えにならない。
#[test]
fn insert_and_delete_with_a_modifier() {
    for (keys, after) in [
        ("C-Insert C-e S-Insert", "abcab|"),
        ("S-Delete C-e S-Insert", "cab|"),
        ("C-Insert Insert C-e S-Insert", "abcab|"),
        ("C-Insert C-e S-Insert Insert C-a x", "x|bcab"),
    ] {
        assert_eq!(Harness::new("¦ab|c").keys(keys).state(), after, "{keys}");
    }
}

/// 取り消しは、本文もカーソルも、続けた操作の 1 回分だけ戻す。
#[test]
fn undoing_takes_back_one_step_of_a_run() {
    for (before, keys, after) in [
        ("|a b c", "M-d M-d C-/", "| b c"),
        ("|abcdef", "C-d C-e Backspace C-/", "bcdef|"),
        ("|abcdef", "C-d C-e Backspace C-/ C-/", "|abcdef"),
        ("|one two three", "M-d C-f M-d C-e C-y M-y C-/", "  three|"),
        ("|one two three", "M-d C-f M-d C-e C-y M-y", "  threeone|"),
        ("a|b", "x y z C-/ C-e M-_", "axyz|b"),
    ] {
        assert_eq!(Harness::new(before).keys(keys).state(), after, "{before:?} {keys}");
    }
}
