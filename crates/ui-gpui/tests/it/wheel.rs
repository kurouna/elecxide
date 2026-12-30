use proptest::prelude::*;
use ui_gpui::input::wheel::Notches;

fn turned(parts: &[f32]) -> Vec<i32> {
    let mut notches = Notches::default();
    parts.iter().map(|rows| notches.turn(*rows)).collect()
}

#[test]
fn one_notch_of_a_wheel_is_one_step() {
    assert_eq!(turned(&[3., 3., -3., 1.]), [1, 1, -1, 1]);
}

#[test]
fn small_moves_add_up() {
    assert_eq!(turned(&[0.25; 9]), [0, 0, 0, 1, 0, 0, 0, 1, 0]);
    assert_eq!(turned(&[0.75, -0.75, -0.25]), [0, 0, -1], "逆に回したら、貯めた分は忘れる");
    let mut notches = Notches::default();
    assert_eq!(notches.turn(0.75), 0);
    notches.rest();
    assert_eq!((notches.turn(0.75), notches.turn(f32::NAN), notches.turn(0.25)), (0, 0, 1));
}

proptest! {
    /// どう細かく分けて届いても、進む段は、回した行の数を超えない。
    #[test]
    fn steps_never_outrun_the_rows(parts in prop::collection::vec(0f32..2., 0..60)) {
        let steps: i32 = turned(&parts).iter().sum();
        let rows: f32 = parts.iter().sum();
        prop_assert!(steps as f32 <= rows + 0.01 && steps >= 0, "{steps} {rows}");
    }
}
