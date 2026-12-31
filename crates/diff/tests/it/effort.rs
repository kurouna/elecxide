//! 手間の上限で打ち切った答えと、途中でやめること。

use std::cell::Cell;

use diff::{Effort, symbols};
use proptest::prelude::*;

use crate::symbols::random;
use crate::{check, least, size};

/// 似ていない大きなものは、最後まで比べると長い。やめるように言われたら、その場でやめる。
#[test]
fn a_long_search_stops_where_it_is_told() {
    let (a, b) = (random(60_000, 1000, 1), random(60_000, 1000, 2));
    let [x, y] = [&a, &b].map(|side| side.iter().map(u32::to_string).collect::<Vec<_>>());
    let [x, y] = [&x, &y].map(|side| side.iter().map(String::as_str).collect::<Vec<_>>());
    // 何度目に聞かれたときも、それきり聞かれずに終わる
    for most in [0, 1, 2, 3, 10, 50] {
        for is_lines in [true, false] {
            let asked = Cell::new(0);
            let stop = || asked.replace(asked.get() + 1) >= most;
            let effort = Effort::until(&stop);
            let found =
                if is_lines { effort.lines_shown_as([&x, &y], [&x, &y]) } else { effort.symbols(&a, &b) };
            assert!(found.is_none(), "{most} {is_lines}");
            assert_eq!(asked.get(), most + 1, "{is_lines}");
        }
    }
}

/// 書き換えの回数は届かなくても、同じ所を何度も長くたどれば打ち切る。
#[test]
fn following_the_same_things_is_also_work() {
    let side = |every: usize, with: u32| -> Vec<u32> {
        (0..100_000).map(|i| if i % every == 0 { with } else { i as u32 % 2 }).collect()
    };
    let (a, b) = (side(97, 5), side(89, 6));
    assert!(check(&a, &b, &symbols(&a, &b)));
    assert!(check(&b, &a, &symbols(&b, &a)));
}

fn some() -> impl Strategy<Value = Vec<u32>> {
    prop_oneof![
        prop::collection::vec(0u32..3, 0..80),
        prop::collection::vec(0u32..30, 0..80),
        (0u32..9, 0usize..80).prop_map(|(kinds, n)| (0..n as u32).map(|i| i % (kinds + 1)).collect()),
    ]
}

proptest! {
    /// どこで打ち切っても、書き換えは正しい。最少より少ないことはない。
    #[test]
    fn any_limit_gives_a_right_answer(
        a in some(),
        b in some(),
        work in 0usize..300,
        hopeful_steps in 0usize..12,
        fewest_steps in 0usize..12,
    ) {
        let effort = Effort { work, hopeful_steps, fewest_steps, ..Effort::default() };
        let found = effort.symbols(&a, &b).expect("not stopped");
        prop_assert!(check(&a, &b, &found), "{found:?}");
        prop_assert!(size(&found) >= least(&a, &b));
        let [x, y] = [&a, &b].map(|side| side.iter().map(u32::to_string).collect::<Vec<_>>());
        let [x, y] = [&x, &y].map(|side| side.iter().map(String::as_str).collect::<Vec<_>>());
        let found = effort.lines_shown_as([&x, &y], [&x, &y]).expect("not stopped");
        prop_assert!(check(&x, &y, &found), "{found:?}");
    }
}
