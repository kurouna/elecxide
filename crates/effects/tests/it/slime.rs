//! 溶け合う玉の輪郭。

use effects::Point;
use effects::kinds::slime::surface::around;
use proptest::prelude::*;

fn far(edge: &[Point], from: Point) -> (f32, f32) {
    let all = edge.iter().map(|p| (*p - from).length());
    all.fold((f32::MAX, 0.), |(near, far), d| (near.min(d), far.max(d)))
}

#[test]
fn a_ball_alone_is_as_large_as_its_radius() {
    let at = Point::new(-13.7, 40.2);
    let edges = around(&[(at, 10.)], 1.);
    assert_eq!(edges.len(), 1);
    let (near, far) = far(&edges[0], at);
    assert!(near > 9. && far < 11., "{near} から {far}");
}

#[test]
fn near_balls_melt_together_and_far_balls_part() {
    let edges = |gap: f32| around(&[(Point::default(), 8.), (Point::new(gap, 0.), 8.)], 1.).len();
    assert_eq!(edges(17.), 1, "触れる前から、つながる");
    assert_eq!(edges(40.), 2);
    assert_eq!(edges(4000.), 2, "とても遠くても、どちらも見える");
}

#[test]
fn nothing_has_no_outline() {
    assert!(around(&[], 1.).is_empty());
    assert!(around(&[(Point::default(), 0.)], 1.).is_empty());
}

proptest! {
    /// どこにある玉の中心も、どれかの輪の内側にある。
    #[test]
    fn every_ball_is_inside(balls in prop::collection::vec((-150f32..150., -150f32..150., 4f32..12.), 1..9)) {
        let balls: Vec<_> = balls.into_iter().map(|(x, y, r)| (Point::new(x, y), r)).collect();
        let edges = around(&balls, 1.);
        for (at, _) in &balls {
            // 右へ引いた線が輪を横切る数が奇数なら、内側
            let crosses = |edge: &Vec<Point>| {
                let ends = edge.iter().zip(edge.iter().cycle().skip(1));
                ends.filter(|(a, b)| {
                    (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
                }).count()
            };
            prop_assert!(edges.iter().map(crosses).sum::<usize>() % 2 == 1);
        }
    }
}
