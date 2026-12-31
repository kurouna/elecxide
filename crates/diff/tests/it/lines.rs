use std::ops::Range;
use std::time::{Duration, Instant};

use diff::{Change, lines, lines_shown_as};
use proptest::prelude::*;

use crate::symbols::random;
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

/// コメントや属性は、次の行と一緒に足す。
#[test]
fn what_leads_a_line_is_added_with_it() {
    let list = |items: &[&str]| format!("{{\n{}\n}}", items.join("\n"));
    let cases = [
        ["  #[serde(default)]\n  A,", "  #[serde(default)]\n  B,", "  #[serde(default)]\n  C,"],
        ["  /// 未使用\n  a: u32,", "  /// 未使用\n  b: u32,", "  /// 未使用\n  c: u32,"],
        ["  /*\n  */\n  int a;", "  /*\n  */\n  int b;", "  /*\n  */\n  int c;"],
        [
            "  @property\n  def a(self):\n    return 1",
            "  @property\n  def b(self):\n    return 2",
            "  @property\n  def c(self):\n    return 3",
        ],
    ];
    for [a, b, c] in cases {
        let (short, long) = (list(&[a, c]), list(&[a, b, c]));
        assert_eq!(added(&short, &long), [b]);
        let found = of(&long, &short);
        let start = 1 + a.lines().count();
        assert_eq!(found, [change(start..start + b.lines().count(), start..start)], "消したときも同じ");
    }
}

const JSON: [&str; 2] = [
    "[\n    {\n        \"id\": 1\n    },\n    {\n        \"id\": 3\n    }\n]",
    "[\n    {\n        \"id\": 1\n    },\n    {\n        \"id\": 2\n    },\n    {\n        \"id\": 3\n    }\n]",
];

/// 切り口の字下げが浅い所を選ぶ。
#[test]
fn an_element_is_added_whole() {
    assert_eq!(of(JSON[0], JSON[1]), [change(4..4, 4..7)]);
    assert_eq!(of(JSON[1], JSON[0]), [change(4..7, 4..4)]);
}

/// 比べる行から字下げを除いても、置く所は元の行で決める。
#[test]
fn the_shown_lines_choose_the_place() {
    let shown = JSON.map(|text| text.lines().collect::<Vec<_>>());
    let keys = JSON.map(|text| text.lines().map(str::trim).collect::<Vec<_>>());
    let found = lines_shown_as([&keys[0], &keys[1]], [&shown[0], &shown[1]]);
    assert_eq!(found, [change(4..4, 4..7)]);
}

/// 前の切り口と後ろの切り口の、どちらも見る。同じなら後ろ。
#[test]
fn both_ends_count() {
    assert_eq!(of("\np\n\nz", "\np\nq\np\n\nz"), [change(2..2, 2..4)]);
}

/// 片方だけでは届かなくても、上を下へ、下を上へずらせば届く違いは、つなぐ。
#[test]
fn changes_that_meet_halfway_are_joined() {
    assert_eq!(of("a\nx\ny\nb", "a\nx\nk\nx\ny\nm\ny\nb"), [change(2..2, 2..6)]);
}

/// 目印になる行が 1 つも無くても、動いたのが少しなら、最少の答えを探しきる。
#[test]
fn a_moved_block_is_found_without_landmarks() {
    let numbered: Vec<String> = (0..50_000).map(|i| format!("line {i}")).collect();
    let old: Vec<_> = numbered.iter().chain(&numbered).map(String::as_str).collect();
    // 1500 は、最少の答えを求めてみる長さのちょうど端
    for moved in [1000, 1500] {
        let new: Vec<_> = old[moved..].iter().chain(&old[..moved]).copied().collect();
        for (a, b) in [(&old, &new), (&new, &old)] {
            let found = lines(a, b);
            assert!(check(a, b, &found));
            assert!(size(&found) <= 2 * moved, "{}", size(&found));
        }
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

/// 番号の付け方は毎回変わるが、答えは変わらない。
#[test]
fn the_answer_does_not_depend_on_luck() {
    let (a, b) = (mixed(3000, 300, 1), mixed(3000, 300, 2));
    let [a, b] = [&a, &b].map(|lines| borrowed(lines));
    let first = lines(&a, &b);
    assert!(first.len() > 100);
    assert!((0..5).all(|_| lines(&a, &b) == first));
}

/// 同じ行がほどほどにある大きなファイルどうし。目印が無いので、分けながら比べる。
#[test]
fn large_unlike_files_finish() {
    let (a, b) = (mixed(50_000, 2000, 1), mixed(50_000, 2000, 2));
    let [a, b] = [&a, &b].map(|lines| borrowed(lines));
    let started = Instant::now();
    let [there, back] = [(&a, &b), (&b, &a)].map(|(a, b)| {
        let found = lines(a, b);
        assert!(check(a, b, &found));
        size(&found)
    });
    assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
    assert!(there < 98_000 && there.abs_diff(back) * 100 < there, "向きで大きくは違わない: {there} {back}");
    let other: Vec<_> = (0..50_000).map(|i| format!("other {i}")).collect();
    assert_eq!(lines(&a, &borrowed(&other)), [change(0..50_000, 0..50_000)]);
}

/// いくつも続けてつながる。
#[test]
fn many_changes_are_joined_into_one() {
    let (a, b) = (["x"; 4], ["x"; 9]);
    assert_eq!(lines(&a, &b), [change(4..4, 4..9)]);
    let blocks = |n: usize| format!("top\n{}end", "p\nq\n".repeat(n));
    assert_eq!(of(&blocks(2), &blocks(6)), [change(5..5, 5..13)]);
    assert_eq!(of(&blocks(6), &blocks(2)), [change(5..13, 5..5)]);
}

/// 消した所と足した所の間が、どちらかをずらせば無くなるなら、書き換え 1 つにする。
#[test]
fn a_removal_meets_an_addition() {
    let found = of("s\na\nx\nx\nt", "s\nx\nx\nb\nt");
    assert_eq!(size(&found), 2);
    let found = of("s\nx\na\nx\nt", "s\nx\nb\nx\nt");
    assert_eq!(found, [change(2..3, 2..3)]);
}

/// ずらして調べるのは 1,000 行まで。それより長い同じ行の並びでも、正しさと量は変わらない。
#[test]
fn a_long_run_is_right_beyond_the_reach() {
    for n in [998, 999, 1000, 1001, 1002, 2500] {
        let old: Vec<_> = ["top"].into_iter().chain(vec!["x"; n]).chain(["end"]).collect();
        let new: Vec<_> = ["top"].into_iter().chain(vec!["x"; n + 1]).chain(["end"]).collect();
        for (a, b) in [(&old, &new), (&new, &old)] {
            let found = lines(a, b);
            assert!(check(a, b, &found));
            assert_eq!((found.len(), size(&found)), (1, 1), "{n}");
        }
    }
}

/// 空白の種類によらず、浅い所で切る。改行が付いたままでも同じ。
#[test]
fn any_indent_is_read() {
    for (indent, end) in [("    ", ""), ("\t", ""), ("    ", "\r\n"), ("\t", "\n"), (&*" ".repeat(150), "")] {
        let block = |name: &str| [format!("{name} {{{end}"), format!("{indent}x{end}"), format!("}}{end}")];
        let all = |names: &[&str]| names.iter().flat_map(|name| block(name)).collect::<Vec<_>>();
        let (short, long) = (all(&["a", "c"]), all(&["a", "b", "c"]));
        assert_eq!(lines(&borrowed(&short), &borrowed(&long)), [change(3..3, 3..6)], "{indent:?} {end:?}");
    }
    // 全角の空白は字下げに数えないが、落ちずに同じだけの違いになる
    assert_eq!(size(&of("　a\n　b", "　a\n　c\n　b")), 1);
}

/// 空白だけの違いは、比べる行が同じなら違いではない。
#[test]
fn only_the_keys_are_compared() {
    let none: [&[&str]; 2] = [&[], &[]];
    assert_eq!(lines_shown_as(none, none), []);
    assert_eq!(lines_shown_as([&["a", "b"]; 2], [&["a", "b"], &["  a", "\tb "]]), []);
    let removed = lines_shown_as([&["a", "b", "c"], &["a", "c"]], [&[" a", " b", " c"], &["a", "c"]]);
    assert_eq!(removed, [change(1..2, 1..1)]);
    let joined = lines_shown_as(
        [&["x", "a", "a", "y"], &["x", "a", "a", "a", "a", "y"]],
        [&["x", " a", " a", "y"], &["x", " a", " a", " a", " a", "y"]],
    );
    assert_eq!(joined, [change(3..3, 3..5)]);
}

#[test]
#[should_panic(expected = "行の数が違う")]
fn the_shown_lines_must_match_the_keys() {
    _ = lines_shown_as([&["a", "b"], &["a"]], [&["a"], &["a"]]);
}

fn borrowed(lines: &[String]) -> Vec<&str> {
    lines.iter().map(String::as_str).collect()
}

/// `kinds` 種類の行が、偏り無く並ぶもの。
fn mixed(n: usize, kinds: u32, seed: u32) -> Vec<String> {
    random(n, kinds, seed).into_iter().map(|kind| format!("line {kind}")).collect()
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

    /// 見せる行が何であっても、違う所は比べる行だけで決まり、置く所だけが変わる。
    #[test]
    fn the_shown_lines_only_choose_the_place(a in some_lines(), b in some_lines()) {
        let keys = [&a, &b].map(|lines| lines.iter().map(|line| line.trim()).collect::<Vec<_>>());
        let found = lines_shown_as([&keys[0], &keys[1]], [&a, &b]);
        prop_assert!(check(&keys[0], &keys[1], &found), "{found:?}");
        prop_assert_eq!(size(&found), least(&keys[0], &keys[1]));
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

    /// ずらすとつながる違いを、2 つのまま残さない。
    #[test]
    fn no_two_changes_could_touch(a in some_lines(), b in some_lines()) {
        let found = lines(&a, &b);
        for (i, now) in found.iter().enumerate() {
            let (items, r) = match (now.old.is_empty(), now.new.is_empty()) {
                (true, _) => (&b, &now.new),
                (_, true) => (&a, &now.old),
                _ => continue,
            };
            if let Some(last) = i.checked_sub(1).map(|i| &found[i]) {
                let gap = now.old.start - last.old.end;
                prop_assert_ne!(&items[r.start - gap..r.start], &items[r.end - gap..r.end], "{:?}", found);
            }
            if let Some(next) = found.get(i + 1) {
                let gap = next.old.start - now.old.end;
                prop_assert_ne!(&items[r.start..r.start + gap], &items[r.end..r.end + gap], "{:?}", found);
            }
        }
    }

    /// 向きを逆にしても、書き換えの量は同じ。
    #[test]
    fn both_directions_agree(a in some_lines(), b in some_lines()) {
        prop_assert_eq!(size(&lines(&a, &b)), size(&lines(&b, &a)));
    }
}
