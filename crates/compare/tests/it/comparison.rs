use std::cell::Cell;
use std::time::{Duration, Instant};

use compare::{Comparison, Kind, Options, Side};
use proptest::prelude::*;
use text::Text;

fn compared(old: &str, new: &str) -> Comparison {
    Comparison::new(&old.into(), &new.into(), Options::default(), &|| false).expect("not stopped")
}

#[test]
fn both_sides_say_what_to_draw() {
    let found = compared("x\n// old\nint count() {\ny", "x\nint size() {\ny\nnew\nnew");
    let [old, new] = &found.sides;
    assert_eq!(old.rows, [(1..2, Kind::Removed), (2..3, Kind::Changed)]);
    assert_eq!(old.gaps, [(4, 2)]);
    assert_eq!(new.rows, [(1..2, Kind::Changed), (3..5, Kind::Added)], "続く行はまとめる");
    assert_eq!(new.gaps, [(1, 1)]);
    let text = Text::from("x\nint size() {\ny\nnew\nnew");
    let words: Vec<_> = new.words.iter().map(|r| text.slice(r.clone()).into_owned()).collect();
    assert_eq!(words.concat(), "size", "{words:?}");
}

/// 片側だけの行は、組になった行との間に空きを作る。
#[test]
fn gaps_follow_the_pairs() {
    let found = compared("let name = 1;\n// gone", "+\nlet name = 2;\n+\n+");
    let [old, new] = &found.sides;
    assert_eq!(old.rows, [(0..1, Kind::Changed), (1..2, Kind::Removed)]);
    assert_eq!(old.gaps, [(0, 1), (2, 2)]);
    assert_eq!(new.rows, [(0..1, Kind::Added), (1..2, Kind::Changed), (2..4, Kind::Added)]);
    assert_eq!(new.gaps, [(2, 1)]);
}

#[test]
fn a_new_file_is_all_added() {
    let found = compared("", "a\nb");
    assert_eq!(found.sides[0], Side { gaps: vec![(1, 1)], ..Side::default() }, "空の本文も 1 行に見える");
    assert_eq!(found.sides[1].rows, [(0..2, Kind::Added)]);
    assert_eq!(compared("a", "").sides[1], Side::default());
}

/// 違いの多さの 2 乗で遅くなる方法なら、これは数十秒かかる。
#[test]
fn many_differences_are_found_quickly() {
    let text = |every: usize| -> String {
        (0..40_000)
            .map(|i| if i % every == 0 { format!("new {i}\n") } else { format!("line {i}\n") })
            .collect()
    };
    let (old, new) = (text(usize::MAX), text(3));
    let started = Instant::now();
    assert_eq!(compared(&old, &new).hunks.len(), 13_333);
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
}

#[test]
fn it_stops_when_told() {
    assert_eq!(Comparison::new(&"a".into(), &"b".into(), Options::default(), &|| true), None);
}

/// 違いが 1 つでも、大きければ途中でやめる。
#[test]
fn it_stops_inside_a_large_difference() {
    let text = |c: char| (0..1000).map(|i| format!("{c}{i} {c}\n")).collect::<String>();
    let (old, new) = (text('a'), text('b'));
    let asked = Cell::new(0);
    let stop = || asked.replace(asked.get() + 1) >= 10;
    assert_eq!(Comparison::new(&old.as_str().into(), &new.as_str().into(), Options::default(), &stop), None);
}

proptest! {
    /// 空けた分を足せば、どの行も相手と同じ高さに並ぶ。
    #[test]
    fn gaps_line_the_sides_up(a in "[ab\n]{0,40}", b in "[ab\n]{0,40}") {
        let found = compared(&a, &b);
        let height = |side: &Side, line: usize| {
            line + side.gaps.iter().filter(|(at, _)| *at <= line).map(|(_, n)| n).sum::<usize>()
        };
        let (mut i, mut j) = (0, 0);
        for h in &found.hunks {
            for n in 0..h.old.start - i {
                prop_assert_eq!(height(&found.sides[0], i + n), height(&found.sides[1], j + n));
            }
            (i, j) = (h.old.end, h.new.end);
        }
        // 空の本文も、見せるときは 1 行
        let rows = |text: &str| text.split('\n').count();
        prop_assert_eq!(height(&found.sides[0], rows(&a)), height(&found.sides[1], rows(&b)));
    }
}
