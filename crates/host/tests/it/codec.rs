//! 元: elecxzy `electron/main/decodeFile.test.ts`、`utils/encodingUtils.test.ts`

use host::codec::{Decoded, decode, encode};
use proptest::prelude::*;

const JAPANESE: &str = "吾輩は猫である。名前はまだ無い。\nどこで生れたかとんと見当がつかぬ。\n";

fn encoded(s: &str, name: &str) -> Vec<u8> {
    encode(std::iter::once(s), name).expect("encodable")
}

fn exact(content: &str, encoding: &str) -> Decoded {
    Decoded { content: content.into(), encoding: encoding.into(), lossy: false }
}

#[test]
fn every_encoding_offered_is_detected_and_restored() {
    for name in constants::files::ENCODINGS {
        // BOM の無い UTF-16 は、半角文字があるときだけ見分けられる
        let text = match *name {
            "windows-1252" => continue,
            "utf-16le" | "utf-16be" => "plain ascii text\nこれは日本語\n",
            _ => JAPANESE,
        };
        assert_eq!(decode(encoded(text, name)), exact(text, name));
    }
}

#[test]
fn plain_ascii_and_empty_files_are_utf8() {
    assert_eq!(decode(Vec::new()), exact("", "utf-8"));
    assert_eq!(decode(b"abc".to_vec()), exact("abc", "utf-8"));
    assert_eq!(decode(b"\x1B[31mred\x1B[0m".to_vec()).encoding, "utf-8");
}

#[test]
fn a_damaged_utf8_file_is_not_mistaken_for_another_encoding() {
    let mut bytes = JAPANESE.as_bytes().to_vec();
    bytes.insert(3, 0xFF);
    let d = decode(bytes);
    assert_eq!((d.encoding.as_str(), d.lossy), ("utf-8", true));
}

#[test]
fn characters_that_cannot_be_written_are_listed() {
    let encode = |s: &str| encode(std::iter::once(s), "shift_jis");
    assert_eq!(encode("a😀b😀한"), Err(vec!['😀', '한']));
    assert!(encode("表示").is_ok());
}

proptest! {
    /// 失敗を知らせずに、元と違うバイト列になることはない。
    #[test]
    fn a_file_is_either_restored_exactly_or_reported(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let d = decode(bytes.clone());
        if !d.lossy {
            prop_assert_eq!(encode(std::iter::once(&*d.content), &d.encoding), Ok(bytes));
        }
    }

    #[test]
    fn splitting_the_text_does_not_change_the_result(a in "[ -~ぁ-ん亜-腕]{0,40}", b in "[ -~ぁ-ん亜-腕]{0,40}") {
        for name in ["shift_jis", "iso-2022-jp", "utf-16le", "utf-8"] {
            let whole = format!("{a}{b}");
            prop_assert_eq!(encode([&*a, &*b].into_iter(), name), encode(std::iter::once(&*whole), name));
        }
    }
}

/// 半角文字がちょうど 3 割なら、UTF-16 とみなす。
#[test]
fn just_enough_plain_letters_for_utf16() {
    for (plain, expected) in [(30, true), (29, false)] {
        let text = "a".repeat(plain) + &"あ".repeat(100 - plain);
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(bytes).encoding == "utf-16le", expected, "{plain}");
    }
}
