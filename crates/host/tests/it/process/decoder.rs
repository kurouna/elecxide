//! 元: elecxzy `electron/main/shellExecUtils.test.ts` の `isLikelyUtf8` と `createShellStreamDecoder`

use encoding_rs::SHIFT_JIS;
use host::process::decoder::Decoder;
use proptest::prelude::*;

/// 1 つずつ渡したときに出てきた文字。
fn decoded<'a>(chunks: impl IntoIterator<Item = &'a [u8]>) -> Vec<String> {
    let mut decoder = Decoder::new("shift_jis");
    let mut out: Vec<_> = chunks.into_iter().map(|c| decoder.take(c)).collect();
    out.push(decoder.finish());
    out
}

fn sjis(s: &str) -> Vec<u8> {
    SHIFT_JIS.encode(s).0.into_owned()
}

#[test]
fn each_line_is_read_in_its_own_encoding() {
    let both = ["あいう\n".as_bytes(), &sjis("表示\n"), b"plain\n"].concat();
    assert_eq!(decoded([&both[..]]).concat(), "あいう\n表示\nplain\n");
    assert_eq!(
        decoded([&b"\x89\xf3\xff\xff\n"[..]]).concat().chars().last(),
        Some('\n'),
        "読めなくても続ける"
    );
}

#[test]
fn a_character_that_is_split_waits_for_the_rest() {
    let s = "あ😀".as_bytes();
    assert_eq!(decoded([&s[..1], &s[1..4], &s[4..]]), ["", "あ", "😀", ""]);
    let s = sjis("C:\\表>");
    assert_eq!(decoded([&s[..4], &s[4..]]), ["C:\\", "表>", ""]);
    assert_eq!(decoded([&b"C:\\>"[..]]), ["C:\\>", ""], "終わっていない行も、すぐに出す");
    assert_eq!(decoded([&s[..4]]).last().map(String::as_str), Some("\u{fffd}"), "続きが来なかった");
}

/// 前に読めない文字があっても、終わりの切れた文字は、続きを待つ。
#[test]
fn a_bad_byte_before_does_not_break_a_split_character() {
    let s = [&b"\xff "[..], &sjis("表示")].concat();
    let end = s.len() - 1;
    let out = decoded([&s[..end], &s[end..]]).concat();
    assert!(out.ends_with(" 表示"), "{out:?}");
}

proptest! {
    /// どこで切れて届いても、同じ文字になる。
    #[test]
    fn where_it_is_split_does_not_matter(
        lines in proptest::collection::vec(("[ -~]{0,5}[あ-ん漢字表示]{1,8}[ -~]{0,5}", any::<bool>()), 0..8),
        cuts in proptest::collection::vec(any::<proptest::sample::Index>(), 0..10),
    ) {
        let mut bytes = Vec::new();
        let mut text = String::new();
        for (line, is_old) in lines {
            let line = line + "\n";
            text.push_str(&line);
            bytes.extend(if is_old { sjis(&line) } else { line.into_bytes() });
        }
        let mut at: Vec<_> = cuts.iter().map(|c| c.index(bytes.len() + 1)).collect();
        at.sort_unstable();
        let ends = at.iter().copied().chain([bytes.len()]);
        let starts = std::iter::once(0).chain(at.iter().copied());
        let chunks: Vec<_> = starts.zip(ends).map(|(a, b)| &bytes[a..b]).collect();
        prop_assert_eq!(decoded(chunks).concat(), text);
    }
}
