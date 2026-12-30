//! 点滅と、滑らかな移動。

use std::time::Duration;

use constants::effects::{BLINK_COUNT, BLINK_HALF, GLIDE};
use effects::{Next, Point, Seen, Stage};

use crate::{HOME, seen, stage};

fn is_on(stage: &Stage<u32>, now: Duration) -> bool {
    stage.caret(now).expect("カーソル").is_on
}

#[test]
fn it_starts_lit_and_alternates() {
    let stage = stage("off");
    assert!(is_on(&stage, Duration::ZERO));
    assert!(is_on(&stage, BLINK_HALF - Duration::from_millis(1)));
    assert!(!is_on(&stage, BLINK_HALF));
    assert!(is_on(&stage, BLINK_HALF * 2));
}

#[test]
fn it_wakes_only_when_the_look_changes() {
    let stage = stage("off");
    let early = Duration::from_millis(100);
    assert_eq!(stage.next(early), Next::After(BLINK_HALF - early));
    assert_eq!(stage.next(BLINK_HALF), Next::After(BLINK_HALF));
}

#[test]
fn it_rests_lit_after_enough_blinks() {
    let stage = stage("off");
    let end = BLINK_HALF * 2 * BLINK_COUNT;
    assert!(!is_on(&stage, end - Duration::from_millis(1)));
    assert!(is_on(&stage, end));
    assert_eq!(stage.next(end), Next::Stop);
}

#[test]
fn any_input_lights_it_again() {
    let mut stage = stage("off");
    let later = BLINK_HALF * 2 * BLINK_COUNT + BLINK_HALF;
    let dark = BLINK_HALF * 3 / 2;
    stage.show(Some(seen(HOME)), dark);
    assert!(!is_on(&stage, dark), "裏の返事で描き直しても、点滅は乱れない");
    // 動かなくても、打てば点き直す
    stage.touch(later);
    assert!(is_on(&stage, later));
    assert_eq!(stage.next(later), Next::After(BLINK_HALF));
}

#[test]
fn no_caret_needs_no_frames() {
    let mut stage = stage("off");
    stage.show(Some(Seen { caret: None, ..seen(HOME) }), Duration::ZERO);
    assert_eq!(stage.caret(Duration::ZERO), None);
    assert_eq!(stage.next(Duration::ZERO), Next::Stop);
    stage.show(None, Duration::ZERO);
    assert_eq!(stage.next(Duration::ZERO), Next::Stop);
}

#[test]
fn it_glides_only_when_asked() {
    let to = HOME + Point::new(40., 0.);
    let now = Duration::from_secs(1);
    let mut stage = stage("off");
    stage.show(Some(seen(to)), now);
    assert_eq!(stage.caret(now).map(|c| c.at), Some(to));

    stage.show(Some(seen(HOME)), now);
    stage.choose("off", true);
    stage.show(Some(seen(to)), now);
    assert_eq!(stage.caret(now).map(|c| c.at), Some(HOME));
    assert_eq!(stage.next(now), Next::Frame);
    let half = stage.caret(now + GLIDE / 2).expect("カーソル").at;
    assert!(half.x > HOME.x && half.x < to.x);
    assert_eq!(stage.caret(now + GLIDE).map(|c| c.at), Some(to));
    assert_ne!(stage.next(now + GLIDE), Next::Frame);
}

#[test]
fn scrolling_does_not_glide() {
    let mut stage = stage("off");
    stage.choose("off", true);
    let (up, now) = (Point::new(0., -60.), Duration::from_secs(1));
    stage.show(Some(Seen { shift: up, ..seen(HOME + up) }), now);
    assert_eq!(stage.caret(now).map(|c| c.at), Some(HOME + up));
}

#[test]
fn another_buffer_does_not_glide() {
    let mut stage = stage("off");
    stage.choose("off", true);
    let (to, now) = (Point::new(300., 300.), Duration::from_secs(1));
    stage.show(Some(Seen { key: 2, ..seen(to) }), now);
    assert_eq!(stage.caret(now).map(|c| c.at), Some(to));
}
