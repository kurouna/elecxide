use lexicon::{Imported, NOUN, PARTS, Word, import, part_named};
use proptest::prelude::*;

use crate::word;

fn part(name: &str) -> usize {
    part_named(name).expect("part")
}

#[test]
fn the_text_of_microsoft_ime() {
    let text = "\u{feff}!Microsoft IME Dictionary Tool\r\n!Version:\r\n\r\nきしゃ\t貴社\t名詞\t会社\r\n\
                でんき\t電気\tさ変名詞\r\nえれく\telecxzy";
    let company = Word { comment: "会社".into(), ..word("きしゃ", "貴社", NOUN) };
    let words = vec![company, word("でんき", "電気", part("名詞サ変")), word("えれく", "elecxzy", NOUN)];
    assert_eq!(import(text), Imported { words, ..Imported::default() });
}

#[test]
fn lines_that_cannot_be_read_are_counted() {
    let long = format!("長い\t{}", "あ".repeat(101));
    let text = format!(
        "かお\t(^^)\t顔文字\nふしぎ\t不思議\tふしぎ品詞\nよみだけ\n\tたんごだけ\tべつの\n{long}\n記者\t記者"
    );
    let read = import(&text);
    assert_eq!(read.words, [word("かお", "(^^)", part("顔文字")), word("ふしぎ", "不思議", NOUN)]);
    // 読めない行の品詞は、知らない品詞に数えない
    assert_eq!((read.unknown, read.invalid), (vec!["ふしぎ品詞".to_owned()], 4));
}

#[test]
fn comments_of_mozc_are_skipped() {
    let read = import("# Google Japanese Input user dictionary\n#comment\n#\tシャープ\t記号\nキシャ\t貴社");
    assert_eq!(read.words, [word("#", "シャープ", part("記号")), word("きしゃ", "貴社", NOUN)]);
    assert_eq!(read.invalid, 0);
}

#[test]
fn words_without_a_part_of_speech_in_mozc_are_left_out() {
    let read = import(
        "たべる\t食べる\t一段動詞\nうく\t浮く\tカ行上二段\nたる\t足る\tカ行上二段\nしぬ\t死ぬ\tナ変動詞",
    );
    assert_eq!(read.words, [word("たべる", "食べる", part("動詞一段"))]);
    assert_eq!((read.skipped, read.skipped_parts), (3, vec!["カ行上二段".into(), "ナ変動詞".into()]));
    assert!(read.unknown.is_empty());
}

proptest! {
    #[test]
    fn what_was_written_is_read(
        words in prop::collection::vec(("[あいゔー・a1〜][あいゔー・a1!〜]{0,5}", "[あア漢字🚂a]{1,6}", 0..45_usize), 0..10)
    ) {
        let text: Vec<_> = words.iter().map(|(r, w, p)| format!("{r}\t{w}\t{}", PARTS[*p])).collect();
        let words = words.iter().map(|(r, w, p)| word(r, w, *p)).collect();
        prop_assert_eq!(import(&text.join("\n")), Imported { words, ..Imported::default() });
    }
}
