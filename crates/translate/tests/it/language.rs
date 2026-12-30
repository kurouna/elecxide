//! 元: elecxzy `src/utils/translate/languages.test.ts`、`translateText.test.ts`。

use std::collections::BTreeSet;

use proptest::prelude::*;
use translate::{LANGUAGES, Language, default_target};

fn found(typed: &str) -> Option<&'static str> {
    Language::find(typed).map(|l| l.code)
}

#[test]
fn a_language_is_found_by_its_code_or_name() {
    assert_eq!(found("ja"), Some("ja"));
    assert_eq!(found(" EN "), Some("en"));
    assert_eq!(found("chinese (simplified)"), Some("zh-hans"));
    assert_eq!(found("ja(easy)"), Some("ja-easy"));
    for unknown in ["", "e", "Klingon", "en-US", "pt"] {
        assert_eq!(found(unknown), None, "{unknown}");
    }
}

#[test]
fn every_language_is_listed_once_with_a_code_the_model_takes() {
    let codes: BTreeSet<_> = LANGUAGES.iter().map(|l| l.code).collect();
    let names: BTreeSet<_> = LANGUAGES.iter().map(|l| l.name).collect();
    assert_eq!((codes.len(), names.len()), (LANGUAGES.len(), LANGUAGES.len()));
    for Language { code, name } in LANGUAGES {
        let (main, rest) = code.split_once('-').unwrap_or((code, "abcd"));
        let is_lower = |s: &str| s.bytes().all(|b| b.is_ascii_lowercase());
        assert!(
            (2..=3).contains(&main.len()) && rest.len() == 4 && is_lower(main) && is_lower(rest),
            "{code}"
        );
        assert_eq!((found(code), found(name)), (Some(*code), Some(*code)));
    }
    assert_eq!(LANGUAGES[..3].iter().map(|l| l.code).collect::<Vec<_>>(), ["ja", "ja-easy", "en"]);
}

#[test]
fn styles_are_only_for_plain_japanese() {
    let styled: Vec<_> = LANGUAGES.iter().filter(|l| l.has_styles()).map(|l| l.code).collect();
    assert_eq!(styled, ["ja"]);
}

#[test]
fn japanese_is_translated_into_english_and_the_rest_into_japanese() {
    for (text, target) in [
        ("今日は良い天気です。", "en"),
        ("GitHub の Pull Request を確かめる", "ja"),
        ("設定は config.json に書く", "en"),
        ("ｶﾀｶﾅ", "en"),
        ("Hello, world.", "ja"),
        ("Привет", "ja"),
        ("1234 !?", "ja"),
        ("", "ja"),
    ] {
        assert_eq!(default_target(text).code, target, "{text}");
    }
}

proptest! {
    #[test]
    fn anything_typed_is_answered(typed in "\\PC{0,12}") {
        if let Some(code) = found(&typed) {
            prop_assert!(LANGUAGES.iter().any(|l| l.code == code));
        }
        let target = default_target(&typed).code;
        prop_assert!(target == "ja" || target == "en");
    }
}
