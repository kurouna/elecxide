//! 元: elecxzy `src/utils/migemo/{romaji,matcher}.test.ts`

use constants::migemo::MAX_QUERY;
use migemo::{Query, Segment, is_japanese};
use proptest::prelude::*;

fn needles(typed: &str, segments: &[(&str, &[&str])]) -> Vec<String> {
    let segment = |(reading, words): &(&str, &[&str])| Segment {
        reading: (*reading).to_owned(),
        candidates: words.iter().map(|w| (*w).to_owned()).collect(),
    };
    let segments: Vec<_> = segments.iter().map(segment).collect();
    Query::read(typed).unwrap_or_else(|| panic!("{typed} が読めない")).needles(&segments)
}

#[track_caller]
fn has(needles: &[String], words: &[&str]) {
    for word in words {
        assert!(needles.iter().any(|n| n == word), "{word} が無い: {needles:?}");
    }
}

#[track_caller]
fn lacks(needles: &[String], words: &[&str]) {
    for word in words {
        assert!(!needles.iter().any(|n| n == word), "{word} がある: {needles:?}");
    }
}

fn key(typed: &str) -> Option<String> {
    Query::read(typed)?.key()
}

#[test]
fn romaji_is_read_as_people_type_it() {
    for (typed, kana) in [
        ("kisha", "きしゃ"),
        ("kisya", "きしゃ"),
        ("tsukue", "つくえ"),
        ("tukue", "つくえ"),
        ("chiisai", "ちいさい"),
        ("tiisai", "ちいさい"),
        ("fuji", "ふじ"),
        ("huzi", "ふじ"),
        ("jidousha", "じどうしゃ"),
        ("zyagaimo", "じゃがいも"),
        ("jyuusu", "じゅうす"),
        ("cha", "ちゃ"),
        ("tya", "ちゃ"),
        ("cya", "ちゃ"),
        ("gakkou", "がっこう"),
        ("matcha", "まっちゃ"),
        ("shimbun", "しんぶん"),
        ("sampo", "さんぽ"),
        ("kanji", "かんじ"),
        ("kan'i", "かんい"),
        ("kani", "かに"),
        ("shinbun", "しんぶん"),
        ("ko-hi-", "こーひー"),
        ("wo", "を"),
        ("xa", "ぁ"),
        ("la", "ぁ"),
        ("ltu", "っ"),
        ("xtsu", "っ"),
        ("xya", "ゃ"),
        ("xwa", "ゎ"),
        ("xka", "ゕ"),
        ("lke", "ゖ"),
        ("xn", "ん"),
        ("fa", "ふぁ"),
        ("thi", "てぃ"),
        ("dhu", "でゅ"),
        ("kwa", "くぁ"),
        ("twu", "とぅ"),
        ("ye", "いぇ"),
        ("va", "ゔぁ"),
        ("she", "しぇ"),
        ("je", "じぇ"),
        ("che", "ちぇ"),
        ("tsa", "つぁ"),
        ("di", "ぢ"),
        ("du", "づ"),
        ("nya", "にゃ"),
        ("hyakuen", "ひゃくえん"),
        ("hon'ya", "ほんや"),
        ("ka'ki", "かき"),
    ] {
        has(&needles(typed, &[]), &[kana, typed]);
    }
}

#[test]
fn double_n_before_a_vowel_is_read_both_ways() {
    has(&needles("onna", &[]), &["おんな", "おんあ", "オンナ"]);
    has(&needles("konnichiha", &[]), &["こんにちは", "こんいちは"]);
    // 2 通りに読める所が続いても、自然な読みは落ちない
    has(&needles("onnanoonnanoonnanoonna", &[]), &["おんなのおんなのおんなのおんな"]);
}

#[test]
fn what_is_not_romaji_is_searched_as_it_is() {
    for typed in ["str", "function", "xyz", "q", "kk-", "bcd", "hello", "Kisha", "-ko", "ki sha", "ki1", ""] {
        assert_eq!(Query::read(typed), None, "{typed}");
    }
    for typed in ["サガス", "探す", "さがs", "さ が", &"あ".repeat(33), &"a".repeat(33)] {
        assert_eq!(Query::read(typed), None, "{typed}");
    }
}

#[test]
fn an_unfinished_syllable_finds_every_continuation() {
    let found = needles("kis", &[]);
    has(&found, &["kis", "きさ", "きし", "きしゃ", "キシ", "きっ"]);
    lacks(&found, &["き"]);
    let found = needles("ky", &[]);
    has(&found, &["きゃ", "きゅ", "きょ"]);
    lacks(&found, &["き"]);
    has(&needles("hon", &[]), &["ほん", "ほな", "ほにゃ"]);
    has(&needles("kitt", &[]), &["きった", "きっちゃ"]);
}

#[test]
fn candidates_are_joined() {
    has(&needles("kisha", &[("きしゃ", &["記者", "汽車"])]), &["記者", "汽車", "きしゃ", "キシャ", "kisha"]);
    let found = needles("kishaga", &[("きしゃ", &["記者", "汽車"]), ("が", &["が", "蛾"])]);
    has(&found, &["汽車が", "記者が", "記者蛾", "きしゃが", "キシャガ", "記者ガ"]);
    has(&needles("kishag", &[("きしゃ", &["汽車"])]), &["汽車が", "汽車ご", "汽車っ"]);
}

#[test]
fn the_rest_of_the_reading_follows_the_candidates() {
    let found = needles("kishanokaigi", &[("きしゃの", &["記者の"])]);
    has(&found, &["記者のかいぎ"]);
    lacks(&found, &["記者の"]);
    // 読みが食い違う候補は使わない
    assert!(!needles("kisha", &[("きさ", &["奇差"])]).iter().any(|n| n.contains("奇差")));
}

#[test]
fn there_are_never_too_many_words() {
    let words: Vec<String> = (0..10).map(|i| format!("候{i}")).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let found = needles("kishanok", &[("きしゃ", &words), ("の", &words)]);
    assert!(found.len() <= 400);
    // どの文節も、上の候補は残る
    has(&found, &["候0候0か", "候3候3か"]);
    lacks(&found, &["候0候0きゃ"]);
    let four = [("か", &*words), ("き", &*words), ("く", &*words), ("け", &*words)];
    assert!(needles("kakikukeko", &four).len() <= 400);
}

#[test]
fn unusable_candidates_are_dropped() {
    let found = needles("kisha", &[("きしゃ", &["", "a\nb", "記\0者", "記者"])]);
    has(&found, &["記者"]);
    assert!(found.iter().all(|n| !n.is_empty() && !n.contains(char::is_control)));
}

#[test]
fn what_is_looked_up() {
    for (typed, expected) in [
        ("kisha", Some("kisha")),
        ("hon", Some("hon")),
        ("kishag", Some("kisha")),
        ("gakkout", Some("gakkou")),
        ("gakkoutt", Some("gakkou")),
        ("kitt", None),
        ("kan'i", Some("kanni")),
        ("ka'ki", Some("kaki")),
        ("shimbun", Some("shinbun")),
        ("sampo", Some("sanpo")),
        ("ki", None),
        ("kis", None),
        ("config", Some("confi")),
        ("buffer", Some("buffe")),
        ("nihong", Some("nihon")),
        // 頭だけ読めても、全体が読めなければ使わない
        ("function", None),
        ("string", None),
        ("さがす", Some("さがす")),
        ("こーひー", Some("こーひー")),
        ("さ", None),
    ] {
        assert_eq!(key(typed).as_deref(), expected, "{typed}");
    }
}

#[test]
fn hiragana_is_its_own_reading() {
    let sagasu: (&str, &[&str]) = ("さがす", &["探す", "捜す"]);
    assert_eq!(needles("さがす", &[]), ["さがす", "サガス"]);
    has(&needles("さがす", &[sagasu]), &["さがす", "サガス", "探す", "捜す"]);
    let found = needles("さがすの", &[sagasu]);
    has(&found, &["探すの", "捜すの"]);
    lacks(&found, &["探す"]);
    assert_eq!(needles("みつける", &[sagasu]), ["みつける", "ミツケル"]);
}

#[test]
fn japanese_letters() {
    assert!("きしゃ記者キシャー".chars().all(is_japanese));
    assert!(!"abc 、。１".chars().any(is_japanese));
}

/// つづりを直すと、打ったものより長くなる。長さの上限は、打った長さで数える。
#[test]
fn a_query_as_long_as_allowed_still_has_a_key() {
    let typed = "onna".repeat(MAX_QUERY / 4);
    assert_eq!(key(&typed), Some("onnna".repeat(MAX_QUERY / 4)));
    assert_eq!(key(&format!("{typed}o")), None);
}

/// Mozc は `nn` で「ん」を決めてしまうので、な行と「や」行の前では、もう 1 つ要る。
#[test]
fn a_double_n_is_spelled_as_mozc_reads_it() {
    for (typed, sent) in [
        ("onna", "onnna"),
        ("konnichiha", "konnnichiha"),
        ("konnnichiha", "konnnichiha"),
        ("kinnyuu", "kinnnyuu"),
        ("konna", "konnna"),
        ("kon'na", "konnna"),
        ("kan'i", "kanni"),
        ("minna", "minnna"),
        ("honn", "honn"),
        ("hon", "hon"),
        ("kanji", "kanji"),
        ("annnai", "annnai"),
        ("shimbun", "shinbun"),
    ] {
        assert_eq!(key(typed).as_deref(), Some(sent), "{typed}");
    }
}

proptest! {
    #[test]
    fn any_letters(typed in "[a-z'-]{0,32}") {
        let Some(query) = Query::read(&typed) else { return Ok(()) };
        let found = query.needles(&[]);
        prop_assert!(found.contains(&typed) && found.len() <= 400);
        prop_assert!(found.windows(2).all(|w| w[0].chars().count() >= w[1].chars().count()));
        if let Some(key) = query.key() {
            prop_assert!(key.starts_with(|c: char| c.is_ascii_lowercase() || c == '-'));
            prop_assert!(key.len() <= 32 && key.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
        }
    }

    #[test]
    fn any_kana(typed in "[あいがさざたっゃんー]{1,12}") {
        let query = Query::read(&typed).expect("kana");
        prop_assert!(query.is_kana() && query.needles(&[]).contains(&typed));
        prop_assert_eq!(query.key(), (typed.chars().count() >= 2).then_some(typed));
    }
}
