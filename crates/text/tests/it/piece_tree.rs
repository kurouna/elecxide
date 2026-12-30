//! elecxzy: src/core/PieceTable.test.ts
//!
//! 素朴な文字列に同じ編集を当てた結果と突き合わせる。サロゲートペアのケースは「文字の途中」のケースに読み替えた。

use std::ops::Range;

use constants::text::{MAX_PIECE_BYTES, MERGE_PIECE_BYTES};
use proptest::prelude::*;
use text::{LineCol, Text};

fn lc(line: usize, col: usize) -> LineCol {
    LineCol { line, col }
}

fn assert_consistent(t: &Text, s: &str) {
    assert_eq!(t.structure_errors(), Vec::<String>::new());
    assert_eq!(t.to_string(), s);
    assert_eq!(t.len(), s.len());
    let lines: Vec<&str> = s.split('\n').collect();
    assert_eq!(t.line_count(), lines.len());
    let mut start = 0;
    for (n, line) in lines.iter().enumerate() {
        assert_eq!(t.line_start(n), start, "line {n}");
        assert_eq!(t.line(n), *line);
        assert_eq!(t.line_range(n), start..start + line.len());
        for (col, _) in line.char_indices().chain([(line.len(), ' ')]) {
            assert_eq!(t.line_col(start + col), lc(n, col));
            assert_eq!(t.offset_of(lc(n, col)), start + col);
        }
        start += line.len() + 1;
    }
    for (at, c) in s.char_indices() {
        assert_eq!(t.char_at(at), Some(c));
        assert_eq!(t.char_before(at + c.len_utf8()), Some(c));
    }
    let third = t.floor(s.len() / 3);
    let half = t.floor(s.len() / 2);
    for range in [0..half, third..half, half..s.len() + 9, s.len()..s.len() + 5] {
        assert_eq!(t.slice(range.clone()), s[range.start..range.end.min(s.len())]);
    }
}

fn edited(source: &str, edits: &[(Range<usize>, &str)]) -> (Text, String) {
    let (mut t, mut s) = (Text::from(source), source.to_owned());
    for (range, with) in edits {
        t.replace(range.clone(), with);
        s.replace_range(range.clone(), with);
    }
    (t, s)
}

#[test]
fn empty() {
    let t = Text::default();
    assert_consistent(&t, "");
    assert_eq!(t.line_count(), 1);
    assert_eq!(t.line_col(0), lc(0, 0));
    assert_eq!(t.char_at(0), None);
    assert_eq!(t.char_before(0), None);
}

#[test]
fn insert_into_empty() {
    let (t, s) = edited("", &[(0..0, "hello")]);
    assert_consistent(&t, &s);
}

#[test]
fn insert_at_start_end_and_middle() {
    let (t, s) = edited("hello", &[(0..0, "X"), (6..6, "Z"), (3..3, "___")]);
    assert_eq!(s, "Xhe___lloZ");
    assert_consistent(&t, &s);
}

#[test]
fn delete_across_pieces() {
    let big = "abcdefghi\n".repeat(MERGE_PIECE_BYTES / 5);
    let (t, s) = edited(&big, &[(700..700, &big), (1400..1400, &big), (650..5000, "")]);
    assert!(t.piece_count() > 1);
    assert_consistent(&t, &s);
}

#[test]
fn delete_everything() {
    let (t, s) = edited("hello\nworld", &[(0..11, "")]);
    assert_consistent(&t, &s);
    assert_eq!(t.piece_count(), 0);
}

#[test]
fn keeps_cr_and_counts_only_lf() {
    assert_consistent(&"a\r\nb\r\nc".into(), "a\r\nb\r\nc");
    let t = Text::from("a\rb\rc");
    assert_eq!(t.line_count(), 1);
    assert_eq!(t.line_start(1), 5);
    assert_eq!(t.line_col(3), lc(0, 3));
}

#[test]
fn line_starts_and_columns() {
    let t = Text::from("line0\nline1\n\nline3");
    assert_consistent(&t, "line0\nline1\n\nline3");
    assert_eq!([0, 1, 2, 3].map(|l| t.line_start(l)), [0, 6, 12, 13]);
    assert_eq!(t.line_col(13), lc(3, 0));
    assert_eq!(t.line_col(18), lc(3, 5));
}

#[test]
fn trailing_newline_makes_an_empty_last_line() {
    let t = Text::from("a\n");
    assert_eq!((t.len(), t.line_count(), t.line_start(1)), (2, 2, 2));
    assert_eq!(t.line_col(2), lc(1, 0));
    assert_eq!(t.line_col(1), lc(0, 1));
    assert_eq!(t.slice(2..7), "");
    assert_eq!(t.line(1), "");
}

#[test]
fn positions_outside_the_text_are_clamped() {
    let t = Text::from("ab\ncd");
    assert_eq!(t.line_col(100), lc(1, 2));
    assert_eq!(t.line_start(99), 5);
    assert_eq!(t.offset_of(lc(0, 99)), 2);
    assert_eq!(t.offset_of(lc(9, 0)), 5);
    let mut u = t.clone();
    assert_eq!(u.replace(50..60, "!"), 5..5);
    assert_consistent(&u, "ab\ncd!");
    u.replace(4..60, "");
    assert_consistent(&u, "ab\nc");
}

#[test]
fn never_splits_a_character() {
    let mut t = Text::from("a😀b");
    assert_eq!((t.floor(3), t.ceil(3)), (1, 5));
    assert_eq!(t.slice(1..2), "😀");
    assert_eq!(t.char_at(3), Some('😀'));
    // 途中への挿入は文字の手前へ、途中までの削除は文字ごと
    t.replace(2..2, "x");
    assert_consistent(&t, "ax😀b");
    t.replace(3..4, "");
    assert_consistent(&t, "axb");
}

#[test]
fn empty_edit_is_a_no_op() {
    let (t, s) = edited("hello", &[(2..2, ""), (2..2, "X")]);
    assert_consistent(&t, &s);
    #[expect(clippy::reversed_empty_ranges)]
    let reversed = Text::from("abc").replace(2..1, "");
    assert_eq!(reversed, 2..2);
}

#[test]
fn clones_are_independent() {
    let mut a = Text::from("one\ntwo\n");
    let mut b = a.clone();
    b.replace(0..3, "1");
    let mut c = b.clone();
    a.replace(8..8, "three\n");
    c.replace(2..2, "x\ny");
    assert_consistent(&a, "one\ntwo\nthree\n");
    assert_consistent(&b, "1\ntwo\n");
    assert_consistent(&c, "1\nx\nytwo\n");
}

#[test]
fn typing_does_not_grow_the_tree() {
    let source = "word ".repeat(MAX_PIECE_BYTES);
    let mut t = Text::from(source.clone());
    let before = t.piece_count();
    let mut s = source;
    let at = s.len() / 2;
    for i in 0..500 {
        t.replace(at + i..at + i, "x");
        s.insert(at + i, 'x');
    }
    assert!(t.piece_count() <= before + 3, "{} -> {}", before, t.piece_count());
    // 打った分を消せば、間の piece も残らない
    t.replace(at..at + 500, "");
    s.replace_range(at..at + 500, "");
    assert!(t.piece_count() <= before + 2);
    assert_eq!(t.to_string(), s);
    assert_eq!(t.structure_errors(), Vec::<String>::new());
}

#[test]
fn a_piece_never_ends_inside_a_character() {
    // 1 バイトずらして、全角文字が piece の上限をまたぐようにする
    let s = format!("x{}", "漢字\n".repeat(MAX_PIECE_BYTES));
    let t = Text::from(s.clone());
    assert!(t.piece_count() > 4);
    assert_eq!(t.structure_errors(), Vec::<String>::new());
    assert_eq!(t.to_string(), s);
    assert_eq!(t.line(MAX_PIECE_BYTES - 1), "漢字");
}

fn piece_of_text() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => proptest::collection::vec(prop_oneof![Just("a"), Just("\n"), Just("漢"), Just("😀"), Just("e\u{301}")], 1..6)
            .prop_map(|v| v.concat()),
        // まとめる上限と 1 つの piece の上限をまたぐ大きさ
        1 => (1usize..=2).prop_map(|n| "0123456\n漢".repeat(n * MERGE_PIECE_BYTES / 6)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// 写しを挟みながら編集しても、それぞれが自分の素朴な文字列と一致する。
    #[test]
    fn matches_a_plain_string(edits in proptest::collection::vec(
        (0usize..3, 0.0..1.0f64, 0.0..1.0f64, proptest::option::of(piece_of_text()), any::<bool>()), 1..30)
    ) {
        let mut all = vec![(Text::default(), String::new())];
        for (which, from, size, insert, clone) in edits {
            let which = which % all.len();
            if clone && all.len() < 3 {
                let copy = all[which].clone();
                all.push(copy);
            }
            let (t, s) = &mut all[which];
            let start = s.floor_char_boundary((from * (s.len() + 1) as f64) as usize);
            let end = if insert.is_some() && size < 0.5 { start } else {
                s.ceil_char_boundary(start + (size * size * (s.len() - start) as f64) as usize)
            };
            let insert = insert.unwrap_or_default();
            prop_assert_eq!(t.replace(start..end, &insert), start..end);
            s.replace_range(start..end, &insert);
            prop_assert_eq!(t.structure_errors(), Vec::<String>::new());
        }
        for (t, s) in &all {
            prop_assert_eq!(&t.to_string(), s);
            prop_assert_eq!(t.line_count(), s.matches('\n').count() + 1);
            for (n, (at, _)) in s.match_indices('\n').enumerate() {
                prop_assert_eq!(t.line_start(n + 1), at + 1);
                prop_assert_eq!(t.line_of(at), n);
                prop_assert_eq!(t.line_of(at + 1), n + 1);
            }
        }
    }

    #[test]
    fn small_texts_are_consistent_everywhere(parts in proptest::collection::vec((0.0..1.0f64, piece_of_text()), 1..4)) {
        let (mut t, mut s) = (Text::default(), String::new());
        for (from, part) in parts {
            let part: String = part.chars().take(40).collect();
            let at = s.floor_char_boundary((from * (s.len() + 1) as f64) as usize);
            t.replace(at..at, &part);
            s.insert_str(at, &part);
        }
        assert_consistent(&t, &s);
    }
}
