//! 元: elecxzy `electron/main/{mozcUserDict,mozcUserDictCodec}.test.ts`、`utils/mozc/userDictReading.test.ts`

mod import;
mod storage;

use lexicon::{NOUN, Named, PARTS, Word, normalize_reading, part_named, part_of};

pub fn word(reading: &str, word: &str, part: usize) -> Word {
    Word { reading: reading.into(), word: word.into(), part, comment: String::new() }
}

#[test]
fn parts_of_speech_have_the_numbers_of_mozc() {
    assert_eq!((PARTS.len(), PARTS[13]), (45, "アルファベット"));
    assert_eq!(
        (part_named("名詞"), part_named(" 人名 "), part_named("抑制単語")),
        (Some(NOUN), Some(5), Some(44))
    );
    assert_eq!(part_named("ふしぎな品詞"), None);
}

#[test]
fn names_of_other_input_methods() {
    let part = |name| Named::Part(part_named(name).expect("part"));
    for (name, expected) in [
        ("さ変名詞", part("名詞サ変")),
        ("一段動詞", part("動詞一段")),
        ("カ行五段", part("動詞カ行五段")),
        ("形容動詞", part("名詞形動")),
        ("名詞:ja", part("名詞")),
        ("名詞*", part("名詞")),
        ("ｱﾙﾌｧﾍﾞｯﾄ", part("アルファベット")),
        ("カ行上二段", Named::Missing),
        ("ふしぎ", Named::Unknown),
        ("", Named::Unknown),
        // 濁点から始まるもの
        ("ﾞ", Named::Unknown),
        ("名ﾞ", Named::Unknown),
        ("ｻ変名詞", part("名詞サ変")),
    ] {
        assert_eq!(part_of(name), expected, "{name}");
    }
    for (number, name) in PARTS.iter().enumerate() {
        assert_eq!(part_of(name), Named::Part(number), "{name}");
    }
}

#[test]
fn readings_are_made_even() {
    for (typed, reading) in [
        ("キシャ", "きしゃ"),
        ("ヴァイオリン", "ゔぁいおりん"),
        ("ＡＢＣ１２３！", "ABC123!"),
        ("きしゃー・「」", "きしゃー・「」"),
        ("ー・、。「」『』〜゛゜", "ー・、。「」『』〜゛゜"),
        (" abc-1 ", "abc-1"),
    ] {
        assert_eq!(normalize_reading(typed).as_deref(), Ok(reading));
    }
    for bad in ["記者", "き しゃ", "き　しゃ", "ｷｼｬ", "é", "き\tしゃ"] {
        assert!(normalize_reading(bad).expect_err(bad).contains("hiragana"), "{bad}");
    }
    assert!(normalize_reading(" ").expect_err("empty").contains("empty"));
}

#[test]
fn words_mozc_would_refuse() {
    let refused = |w: Word| w.checked().expect_err("refused");
    assert!(word("あ", &"亜".repeat(100), NOUN).checked().is_ok());
    assert!(word(&"あ".repeat(100), "亜", NOUN).checked().is_ok());
    assert!(refused(word(&"あ".repeat(101), "亜", NOUN)).contains("reading is too long"));
    assert!(refused(word("あ", &"亜".repeat(101), NOUN)).contains("word is too long"));
    assert!(refused(word("あ", " ", NOUN)).contains("word is empty"));
    assert!(refused(word("あ", "記\n者", NOUN)).contains("control"));
    assert!(refused(word("あ", "亜\u{85}亜", NOUN)).contains("control"));
    assert!(refused(Word { comment: "a\u{7}".into(), ..word("あ", "亜", NOUN) }).contains("comment"));
    assert!(refused(word("あ", "亜", 45)).contains("part of speech"));
}
