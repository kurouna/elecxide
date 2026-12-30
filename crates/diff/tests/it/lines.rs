use std::ops::Range;

use diff::{Change, lines};
use proptest::prelude::*;

use crate::{change, check, least, size};

fn of(old: &str, new: &str) -> Vec<Change> {
    lines(&old.lines().collect::<Vec<_>>(), &new.lines().collect::<Vec<_>>())
}

/// 足した行を、そのまま並べる。
fn added(old: &str, new: &str) -> Vec<String> {
    let all: Vec<_> = new.lines().collect();
    of(old, new).into_iter().map(|c| all[c.new].join("\n")).collect()
}

#[test]
fn a_function_is_added_whole() {
    let a = "fn a() {\n    x\n}\n";
    let b = "fn b() {\n    x\n}\n";
    let c = "fn c() {\n    x\n}\n";
    let whole = |body: &str| vec![body.trim_end().to_owned()];
    assert_eq!(added(&format!("{a}{c}"), &format!("{a}{b}{c}")), whole(b), "間に空の行が無くても");
    assert_eq!(added(&format!("{a}\n{c}"), &format!("{a}\n{b}\n{c}")), [b], "空の行は後ろに付く");
    assert_eq!(added(a, &format!("{a}{b}")), whole(b), "終わりに足す");
    assert_eq!(added(c, &format!("{a}{c}")), whole(a), "始めに足す");
}

#[test]
fn a_block_is_added_whole() {
    let old = "do {\n    if a {\n        p\n    }\n    end\n}";
    let new = "do {\n    if a {\n        p\n    }\n    if b {\n        p\n    }\n    end\n}";
    assert_eq!(added(old, new), ["    if b {\n        p\n    }"]);
    let old = "def a():\n    x\ndef c():\n    x";
    let new = "def a():\n    x\ndef b():\n    x\ndef c():\n    x";
    assert_eq!(added(old, new), ["def b():\n    x"]);
}

#[test]
fn a_removed_block_is_shown_the_same_way() {
    let (a, b) = ("fn a() {\n    x\n}\n", "fn b() {\n    x\n}\n");
    assert_eq!(of(&format!("{a}{b}{a}"), &format!("{a}{a}")), [change(3..6, 3..3)]);
}

/// 相手に無い行がいくつ挟まっても、残りの行は対応する。
#[test]
fn lines_found_on_one_side_do_not_hide_the_rest() {
    let old: Vec<_> =
        (0..5000).map(|i| if i % 3 == 0 { format!("old {i}") } else { format!("{i}") }).collect();
    let new: Vec<_> =
        (0..5000).map(|i| if i % 3 == 0 { format!("new {i}") } else { format!("{i}") }).collect();
    let (a, b): (Vec<_>, Vec<_>) = (old.iter().map(|s| &**s).collect(), new.iter().map(|s| &**s).collect());
    let found = lines(&a, &b);
    assert_eq!(found.len(), 1667);
    assert!(found.iter().all(|c| c.old.len() == 1 && c.old == c.new));
}

/// 同じ行ばかりの大きなファイルでも、違う所ごとに端まで行かない。
#[test]
fn long_repetitions_finish() {
    let old = vec!["a"; 200_000];
    let mut new = old.clone();
    (0..2000).for_each(|i| new[i * 100] = "b");
    let found = lines(&old, &new);
    assert!(check(&old, &new, &found));
    assert!(size(&found) <= 4000 + 2);
}

/// 大きなファイルの中でかたまりを写したり動かしたりしても、違う所はその分だけ。どちら向きに比べても同じ。
#[test]
fn moved_blocks_are_the_only_changes() {
    let numbered: Vec<String> = (0..100_000).map(|i| format!("line {i}")).collect();
    // 5 行に 1 行は、ほかにもある行
    let line = |i: usize| if i.is_multiple_of(5) { "}" } else { numbered[i].as_str() };
    let part = |r: Range<usize>| r.map(line);
    let whole: Vec<_> = part(0..100_000).collect();
    let copied: Vec<_> = part(0..10_000)
        .chain(part(50_000..50_300))
        .chain(part(10_000..90_000))
        .chain(part(20_000..20_300))
        .chain(part(90_000..100_000))
        .collect();
    let moved = |n: usize| part(100_000 - n..100_000).chain(part(0..100_000 - n)).collect::<Vec<_>>();
    // 9,000 行を動かすと、最少の答えを探すのをあきらめて、目印で分ける
    for (new, most) in [(copied, 600), (moved(300), 600), (moved(9000), 18_000)] {
        for (a, b) in [(&whole, &new), (&new, &whole)] {
            let found = lines(a, b);
            assert!(check(a, b, &found));
            assert!(size(&found) <= most, "{} {most}", size(&found));
        }
    }
}

/// 段落は、空の行で切れる所に置く。途中の同じ行で切ると、2 つの段落に分かれて見える。
#[test]
fn a_paragraph_is_added_whole() {
    let found = of("h\n\n- p\n- r", "h\n\n- p\n- q\n\n- p\n- r");
    assert_eq!(found, [change(2..2, 2..5)]);
}

/// 目印になる行が 1 つも無くても、動いたのが少しなら、最少の答えを探しきる。
#[test]
fn a_moved_block_is_found_without_landmarks() {
    let numbered: Vec<String> = (0..50_000).map(|i| format!("line {i}")).collect();
    let old: Vec<_> = numbered.iter().chain(&numbered).map(String::as_str).collect();
    let new: Vec<_> = old[1000..].iter().chain(&old[..1000]).copied().collect();
    for (a, b) in [(&old, &new), (&new, &old)] {
        let found = lines(a, b);
        assert!(check(a, b, &found));
        assert!(size(&found) <= 2000, "{}", size(&found));
    }
}

/// 目印の順番が入れ替わっていても、同じ順に並ぶものだけを対応させる。
#[test]
fn swapped_landmarks_do_not_cross() {
    let old: Vec<String> = (0..20_000).map(|i| format!("line {i}")).collect();
    let old: Vec<_> = old.iter().map(String::as_str).collect();
    let new: Vec<_> = old.chunks(2).flat_map(|pair| [pair[1], pair[0]]).collect();
    let found = lines(&old, &new);
    assert!(check(&old, &new, &found));
    assert_eq!(size(&found), 20_000, "2 行ごとに 1 行が動いた");
}

/// 目印の無い所も、分けた中で比べる。
#[test]
fn what_is_between_landmarks_is_compared() {
    let block =
        |i: usize, name: &str| [format!("fn {name}{i}"), "{".into(), format!("{}", i % 9), "}".into()];
    let of = |name| {
        (0..8000).flat_map(|i| block(i, if i.is_multiple_of(4) { "same" } else { name })).collect::<Vec<_>>()
    };
    let (a, b) = (of("old"), of("new"));
    let [a, b] = [&a, &b].map(|lines| lines.iter().map(String::as_str).collect::<Vec<_>>());
    let found = lines(&a, &b);
    assert!(check(&a, &b, &found));
    assert_eq!(size(&found), 6000 * 2, "名前の行だけが違う");
}

fn some_lines() -> impl Strategy<Value = Vec<&'static str>> {
    let line = prop::sample::select(vec!["", "a", "b", "{", "}", "  a", "  b", "  {", "  }", "    a"]);
    prop::collection::vec(line, 0..50)
}

proptest! {
    /// ずらしても、書き換えの正しさと少なさは変わらない。
    #[test]
    fn moving_keeps_the_changes_right_and_small(a in some_lines(), b in some_lines()) {
        let found = lines(&a, &b);
        prop_assert!(check(&a, &b, &found), "{found:?}");
        prop_assert_eq!(size(&found), least(&a, &b));
    }

    /// 違いが多く、行に番号を付けて比べるときも同じ。前と後ろには、番号を付けない同じ所がある。
    #[test]
    fn many_differences_are_right_and_small(
        a in prop::collection::vec(0u8..40, 90..160), b in prop::collection::vec(20u8..60, 90..160),
        head in 0usize..5, tail in 0usize..5,
    ) {
        let whole = |middle: &[u8]| -> Vec<String> {
            let middle = middle.iter().map(|n| format!("{}{n}", " ".repeat(usize::from(n % 3))));
            let same = |n| (0..n).map(|i| format!("same {i}"));
            same(head).chain(middle).chain(same(tail)).collect()
        };
        let (a, b) = (whole(&a), whole(&b));
        let [a, b] = [&a, &b].map(|lines| lines.iter().map(String::as_str).collect::<Vec<_>>());
        let found = lines(&a, &b);
        prop_assert!(check(&a, &b, &found), "{found:?}");
        prop_assert_eq!(size(&found), least(&a, &b));
    }

    /// 向きを逆にしても、書き換えの量は同じ。
    #[test]
    fn both_directions_agree(a in some_lines(), b in some_lines()) {
        prop_assert_eq!(size(&lines(&a, &b)), size(&lines(&b, &a)));
    }
}
