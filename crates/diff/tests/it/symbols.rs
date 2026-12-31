use std::time::{Duration, Instant};

use diff::symbols;
use proptest::prelude::*;

use crate::{change, check, least, size};

/// 論文の例。5 回の書き換えで済む。
#[test]
fn the_example_of_the_paper() {
    let (a, b) = (b"ABCABBA", b"CBABAC");
    let found = symbols(a, b);
    assert!(check(a, b, &found), "{found:?}");
    assert_eq!(size(&found), 5);
}

#[test]
fn small_cases() {
    let of = |a: &str, b: &str| symbols(a.as_bytes(), b.as_bytes());
    assert_eq!(of("", ""), []);
    assert_eq!(of("abc", "abc"), []);
    assert_eq!(of("", "ab"), [change(0..0, 0..2)]);
    assert_eq!(of("ab", ""), [change(0..2, 0..0)]);
    assert_eq!(of("a", "b"), [change(0..1, 0..1)]);
    assert_eq!(of("b", "abc"), [change(0..0, 0..1), change(1..1, 2..3)]);
    assert_eq!(of("abc", "b"), [change(0..1, 0..0), change(2..3, 1..1)]);
    assert_eq!(of("aaa", "aaaa"), [change(3..3, 3..4)], "どこでも同じなら後ろ");
}

/// 離れて見える 2 つの違いも、ずらしてつながるなら 1 つ。
#[test]
fn changes_that_can_touch_are_joined() {
    let (a, b) = (b"xaay", b"xaaaay");
    assert_eq!(symbols(a, b), [change(3..3, 3..5)]);
}

/// 偏りの無い並び。
pub(crate) fn random(n: usize, kinds: u32, seed: u32) -> Vec<u32> {
    let next = |state: &u32| Some(state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    std::iter::successors(Some(seed), next).skip(1).take(n).map(|x| (x >> 16) % kinds).collect()
}

/// 何もかも違っても、長さの 2 乗の時間は掛からない。
#[test]
fn different_inputs_finish() {
    let started = Instant::now();
    let (a, b) = (random(60_000, 20, 1), random(60_000, 20, 2));
    assert!(check(&a, &b, &symbols(&a, &b)));
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
}

/// 探すのを打ち切るほど違うものも、正しく書き換えられ、最少から大きくは離れない。
#[test]
fn what_is_cut_short_is_still_right() {
    let (a, b) = (random(8000, 20, 3), random(8000, 20, 4));
    let found = symbols(&a, &b);
    assert!(check(&a, &b, &found));
    let (size, least) = (size(&found), least(&a, &b));
    assert!(size > least, "打ち切られていないので、試験になっていない");
    assert!(size * 100 <= least * 120, "{size} {least}");
}

/// 一方がもう一方よりずっと長くても、端を越えない。
#[test]
fn very_uneven_inputs() {
    let long: Vec<u32> = (0..5000).map(|i| i % 7).collect();
    for short in [vec![3, 3], vec![9, 3, 9], vec![6, 5, 4, 3, 2, 1, 0], vec![0; 700]] {
        assert!(check(&long, &short, &symbols(&long, &short)));
        assert!(check(&short, &long, &symbols(&short, &long)));
    }
}

/// 1 つか 2 つしか無いものと、長いもの。最少の答えになる。
#[test]
fn a_few_against_many() {
    let long = random(3000, 50, 5);
    for few in [vec![7], vec![7, 7], vec![7, 8], vec![99, 7], vec![99], vec![99, 98]] {
        for (a, b) in [(&few, &long), (&long, &few)] {
            let found = symbols(a, b);
            assert!(check(a, b, &found));
            assert_eq!(size(&found), least(a, b), "{few:?}");
        }
    }
}

/// 長さが大きく違い、打ち切りながら比べるもの。両側からの道が行き違っても、端を越えず、深く潜りもしない。
#[test]
fn long_and_short_inputs_that_are_cut() {
    let finished = std::thread::Builder::new().stack_size(128 * 1024).spawn(|| {
        for (n, m) in [(300_000, 300), (300_000, 700), (200_000, 3000), (60_000, 20_000)] {
            for kinds in [2, 20, 1000] {
                let (a, b) = (random(n, kinds, 1), random(m, kinds, 2));
                assert!(check(&a, &b, &symbols(&a, &b)), "{n} {m} {kinds}");
                assert!(check(&b, &a, &symbols(&b, &a)), "{m} {n} {kinds}");
            }
        }
    });
    finished.expect("thread").join().expect("狭いスタックで足りる");
}

proptest! {
    /// 違う所は、これ以上減らせない。
    #[test]
    fn nothing_smaller_exists(a in prop::collection::vec(0u8..4, 0..60), b in prop::collection::vec(0u8..4, 0..60)) {
        let found = symbols(&a, &b);
        prop_assert!(check(&a, &b, &found), "{found:?}");
        prop_assert_eq!(size(&found), least(&a, &b));
    }
}
