mod language;
mod pieces;
mod run;

use translate::check;

/// 元: elecxzy `TranslateService.test.ts` の `validateRequest`、`TranslateCommands.test.ts` の「待たせる前に断る」。
#[test]
fn text_is_checked_before_anyone_waits() {
    assert_eq!(check(["a"].into_iter()), Ok(()));
    assert_eq!(check([" \n", "\t　"].into_iter()), Err("Nothing to translate".into()));
    assert_eq!(check([].into_iter()), Err("Nothing to translate".into()));
    // 文字で数える。バイトや UTF-16 では数えない
    assert_eq!(check(["🚂".repeat(10_000), "🚂".repeat(10_000)].iter().map(|s| &**s)), Ok(()));
    let long = "🚂".repeat(20_001);
    let expected = "Text is too long to translate (20001 characters, limit 20000)";
    assert_eq!(check([&*long].into_iter()), Err(expected.into()));
}
