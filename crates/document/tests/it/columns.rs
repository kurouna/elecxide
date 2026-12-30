use document::share;
use proptest::prelude::*;

#[test]
fn only_wide_columns_are_narrowed() {
    assert_eq!(share(&[3., 4.], 10., 2.), [3., 4.]);
    assert_eq!(share(&[3., 40., 30.], 23., 2.), [3., 10., 10.]);
    assert_eq!(share(&[3., 6., 100.], 20., 2.), [3., 6., 11.]);
    assert_eq!(share(&[50., 50.], 4., 8.), [8., 8.], "読めない幅にはしない");
    assert!(share(&[], 10., 2.).is_empty());
}

proptest! {
    #[test]
    fn the_space_is_used_up(naturals in prop::collection::vec(0f32..100., 1..8), total in 80f32..300.) {
        let widths = share(&naturals, total, 8.);
        prop_assert!(widths.iter().zip(&naturals).all(|(w, n)| w <= n));
        let (all, wanted) = (widths.iter().sum::<f32>(), naturals.iter().sum::<f32>());
        prop_assert!((all - wanted.min(total)).abs() < 0.1, "{} {}", all, wanted);
    }
}
