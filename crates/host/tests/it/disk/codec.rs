//! 元: elecxzy `electron/main/decodeFile.test.ts`、`utils/encodingUtils.test.ts`

use std::time::Duration;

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

const KANJI: &str = "東京大阪漢字版用仕様株式会社注意更新三日本語文章鈴木田中名前設定一覧値地知段置弾断男";

/// UTF-32 の 1 文字は 4 バイト。BOM の有無と、バイトの並びごとに、書く形を別に決めて比べる。
fn utf32(text: &str, name: &str) -> Vec<u8> {
    let bom = if name.ends_with("-with-signature") { "\u{FEFF}" } else { "" };
    let to_bytes = if name.starts_with("utf-32le") { u32::to_le_bytes } else { u32::to_be_bytes };
    [bom, text].concat().chars().flat_map(|c| to_bytes(c.into())).collect()
}

const UTF32: [&str; 4] = ["utf-32le", "utf-32be", "utf-32le-with-signature", "utf-32be-with-signature"];

#[test]
fn utf32_is_read_and_written_as_it_was() {
    for name in UTF32 {
        for text in [JAPANESE, "plain\r\n", "日本", "한국어 текст 中文", "a😀b\n", "\ta\n"] {
            let bytes = utf32(text, name);
            assert_eq!(encoded(text, name), bytes, "{name} {text:?}");
            assert_eq!(decode(bytes), exact(text, name), "{name} {text:?}");
        }
    }
}

/// UTF-16 の短い文にも、UTF-32 の 1 文字として読めるものがある。BOM も、初めの 2 バイトは同じ。
#[test]
fn utf16_is_not_mistaken_for_utf32() {
    for text in ["ナ\r", "東\n", "㈱\n"] {
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(!decode(bytes).encoding.starts_with("utf-32"), "{text:?}");
    }
    for text in ["\0abc\r\n", "\0a"] {
        assert_eq!(decode(encoded(text, "utf-16le-with-signature")), exact(text, "utf-16le-with-signature"));
    }
    assert_eq!(decode(vec![0; 8]).encoding, "utf-8", "どちらの並びにも読めるものは、決めない");
}

/// NUL で埋めた半角の並びや、数を並べたものは、文章ではない。`あ` の 1 文字だけの UTF-32 は `B0` を埋めたものと同じバイト列なので、
/// BOM が無ければ見分けない。
#[test]
fn padded_letters_and_numbers_are_not_utf32() {
    for padded in ["ab\0\0", "\0\0ab", "en\0\0fr\0\0ja\0\0", "B0\0\0"] {
        assert!(!decode(padded.into()).encoding.starts_with("utf-32"), "{padded:?}");
    }
    for numbers in [[1_u32, 2, 3, 400], [256, 300, 7, 70], [0, 65, 66, 67]] {
        for bytes in [numbers.map(u32::to_le_bytes), numbers.map(u32::to_be_bytes)] {
            assert!(!decode(bytes.concat()).encoding.starts_with("utf-32"), "{numbers:?}");
        }
    }
}

/// 読めない所があれば、見せて、そう知らせる。
#[test]
fn damaged_utf32_is_reported() {
    for name in ["utf-32le-with-signature", "utf-32be-with-signature"] {
        let whole = utf32("ab日本", name);
        let cut = decode(whole[..whole.len() - 1].to_vec());
        assert_eq!((cut.content.as_str(), &*cut.encoding, cut.lossy), ("ab日\u{FFFD}", name, true));
        // 文字の無い番号 (サロゲートと、範囲の外)
        for bad in [0xD800_u32, 0x11_0000] {
            let unit = if name.starts_with("utf-32le") { bad.to_le_bytes() } else { bad.to_be_bytes() };
            let broken = decode([&whole[..], &unit].concat());
            assert_eq!((broken.content.as_str(), broken.lossy), ("ab日本\u{FFFD}", true), "{name} {bad:x}");
            // 半分より多くが傷んでいても、UTF-16 の文として読めたことにしない
            for (text, count) in [("a", 1), ("a", 9), ("", 1), ("日本", 40)] {
                let broken = decode([utf32(text, name), unit.repeat(count)].concat());
                let content = text.to_owned() + &"\u{FFFD}".repeat(count);
                assert_eq!(
                    broken,
                    Decoded { content, encoding: name.into(), lossy: true },
                    "{bad:x} {count}"
                );
            }
        }
        // 1 バイトか 2 バイトずれたもの
        for shift in [1, 2] {
            let bytes = utf32(&"ab日本\n".repeat(20), name);
            let shifted = [&bytes[..4], &vec![0; shift], &bytes[4..]].concat();
            assert!(decode(shifted).lossy, "{name} {shift}");
        }
    }
}

/// 中身の無いものと、傷んだ印の文字 (U+FFFD) を初めから書いてあるもの。傷んではいない。
#[test]
fn a_bare_mark_and_a_written_replacement_are_not_damage() {
    let all =
        constants::files::ENCODINGS.iter().filter(|n| n.starts_with("utf-") && n.ends_with("signature"));
    for name in all {
        for text in ["", "\u{FFFD}", "a\u{FFFD}\u{FFFD}"] {
            assert_eq!(decode(encoded(text, name)), exact(text, name), "{text:?}");
        }
    }
    // BOM が無くても、書き戻せば同じものになる
    for name in ["utf-32le", "utf-32be"] {
        let bytes = utf32("ab\0日本", name);
        let read = decode(bytes.clone());
        assert!(!read.lossy && encoded(&read.content, &read.encoding) == bytes, "{name}: {read:?}");
    }
}

proptest! {
    /// どんな文も、BOM があれば、どの形の Unicode でも元に戻る。BOM の無い UTF-32 も、ふつうの文字が半分あれば見分けられる。
    #[test]
    fn unicode_is_restored(text in "[ -~\\n\\tぁ-ん亜-腕é-ü😀-😎]{1,30}", plain in "[ -~ぁ-ん]{30}") {
        for name in constants::files::ENCODINGS.iter().filter(|n| n.starts_with("utf-") && n.ends_with("signature")) {
            prop_assert_eq!(decode(encoded(&text, name)), exact(&text, name));
        }
        let text = plain + &text;
        for name in ["utf-32le", "utf-32be"] {
            prop_assert_eq!(decode(encoded(&text, name)), exact(&text, name));
        }
    }

    /// よく使う漢字は、英数字とどう並んでいても、日本語の文字コードで読む。EUC-JP では `注data` が `Ãídata` にも
    /// 読めて、決められない。
    #[test]
    fn common_kanji_are_never_western(
        parts in prop::collection::vec(
            prop_oneof![
                prop::sample::select(KANJI.chars().collect::<Vec<_>>()).prop_map(String::from),
                prop::sample::select(vec!["Windows", "API", "v2", "a", "data", "2024", "ﾃｽﾄ", "ﾃﾞｰﾀ"])
                    .prop_map(String::from),
            ],
            1..16,
        ),
        between in prop::sample::select(vec!["", " ", ","]),
    ) {
        let (text, name) = (parts.join(between), "shift_jis");
        prop_assume!(text.chars().any(|c| KANJI.contains(c)));
        // `data段data` は `data’idata` で、`ma’am` や `Shi’ite` と見分けられない
        let is_vowel = |c: char| "段置弾".contains(c);
        prop_assume!(!text.chars().collect::<Vec<_>>().windows(3).any(|w| is_vowel(w[1])
            && w[0].is_ascii_alphabetic() && w[0] != 's' && w[2].is_ascii_lowercase()));
        prop_assert_ne!(decode(encoded(&text, name)).encoding, "windows-1252");
    }

    /// 失敗を知らせずに、元と違う文字になることはない。同じ文字を表すバイト列は、標準のものにそろう。
    #[test]
    fn a_file_is_either_restored_or_reported(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let d = decode(bytes.clone());
        if !d.lossy {
            let written = encode(std::iter::once(&*d.content), &d.encoding).expect("encodable");
            if written != bytes {
                let encoding = encoding_rs::Encoding::for_label(d.encoding.as_bytes()).expect("encoding");
                let (again, is_broken) = encoding.decode_without_bom_handling(&written);
                prop_assert_eq!((&*again, is_broken), (&*d.content, false));
            }
        }
    }

    /// 正しい UTF-8 は、ほかのものと取り違えない。
    #[test]
    fn valid_utf8_is_utf8(text in "[ -~\\n]{0,20}[ぁ-ん亜-腕é-ü😀-😎а-я가-힣]{0,20}[ -~]{0,20}") {
        prop_assert_eq!(decode(text.clone().into_bytes()), exact(&text, "utf-8"));
    }

    /// 1 バイト壊れただけで、全体が化けない。
    #[test]
    fn one_bad_byte_does_not_change_the_encoding(text in "[ぁ-ん亜-腕]{4,40}", at in any::<prop::sample::Index>(), bad in 0x80u8..) {
        let places: Vec<_> = text.char_indices().map(|(i, _)| i).collect();
        let mut bytes = text.into_bytes();
        bytes.insert(*at.get(&places), bad);
        let d = decode(bytes);
        prop_assert_eq!((d.encoding.as_str(), d.lossy), ("utf-8", true));
    }

    #[test]
    fn splitting_the_text_does_not_change_the_result(a in "[ -~ぁ-ん亜-腕]{0,40}", b in "[ -~ぁ-ん亜-腕]{0,40}") {
        for name in ["shift_jis", "iso-2022-jp", "utf-16le", "utf-32be", "utf-8"] {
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

/// 同じ文字に 2 つのコードがある。読み取り専用にすると、ふつうの日本語の文書が編集できない。
/// 元: elecxzy `electron/main/decodeFile.test.ts`
#[test]
fn doubled_codes_of_shift_jis_are_not_damage() {
    let doubled = [
        (b"\xFA\x4A", "Ⅰ"),
        (b"\x87\x9A", "∵"),
        (b"\xFA\x54", "￢"),
        (b"\xEE\xEF", "ⅰ"),
        (b"\xED\x40", "纊"),
    ];
    for (code, letter) in doubled {
        let text = "これは日本語の文書です。";
        let bytes = [&encoded(text, "shift_jis")[..], code, b"\r\n"].concat();
        assert_eq!(decode(bytes), exact(&format!("{text}{letter}\r\n"), "shift_jis"));
    }
}

/// 短い文でも、ほかの国のものを日本語と取り違えない。短い韓国語や、ポルトガル語と中欧の言葉の別のように、バイトからは決められない
/// ものもある。そのときも、同じバイト列に書き戻せる。
#[test]
fn short_texts_of_other_languages() {
    let western = [
        "over the over quick café vu over",
        "Größe und Übermaß: Die Straße ist schön.",
        "Le prix est de 5 € à Paris.",
        "Le café est très bon, déjà vu à la crème brûlée.",
        "3 × 4 = 12 und 12 ÷ 3 = 4, Preis 5 ¤.",
        "Det är en vacker dag på sjön. Vi åker till Åre i år.",
        "Hun går på arbejde, og han spiser smørrebrød på færgen.",
        "Þetta er ýmislegt um þjóðina og sögu hennar á Íslandi.",
        "El niño comió piñata en la mañana. ¿Qué pasó?",
        "hôtel un fenêtre ça les Noël est ça.",
        "corazón está de también el la más en.",
    ];
    let russian = "Съешь же ещё этих мягких французских булок, да выпей чаю.";
    let others = [
        (russian, "windows-1251"),
        (russian, "koi8-u"),
        ("Zażółć gęślą jaźń. Wszystkie dzieci poszły dziś do szkoły, żeby się uczyć.", "windows-1250"),
        ("我们今天去图书馆看书，明天再去公园散步。", "gbk"),
    ];
    let mut wrong = Vec::new();
    for (text, name) in western.map(|text| (text, "windows-1252")).into_iter().chain(others) {
        let bytes = encoded(text, name);
        let d = decode(bytes);
        if (d.content.as_str(), d.lossy) != (text, false) {
            wrong.push((name, d));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// 西欧の文字は、次の文字を巻き込んで漢字に読める。元のバイト列に書き戻せるので、`lossy` にもならない。
#[test]
fn short_western_words_are_not_kanji() {
    for text in [
        "très",
        "João crème",
        "Je suis très content.",
        "Fußball und Bär",
        "süße Grüße",
        "Paramètres généraux",
        "SÃO PAULO",
        "Übergröße",
        "Copyright © 2020 Foo",
        "25°C",
        "§ 5 and Foo®",
        "don’t",
        "I’m sure it’s what we’re after, they’ve said",
        "l’état c’est moi, qu’il dit",
        "D’un côté, il n’a rien, il n’y va pas",
        "L’herbe",
        "Vive l’Europe",
        "aujourd’hui",
        "It’s 5 o’clock",
        "O’Brien",
        "dell’arte",
        "cost: 5€",
        "«oui»",
        "3½ cups, £5, 20 m²",
        "¿Qué tal?",
        "Yes, ma’am. Shi’ite, Xi’an, Ba’ath, ne’er, o’er the land",
        "today’s1 news, don’t2, l’Euro2024, aujourd’hui1, l’article2",
        "quest’anno, rock ’n’ roll",
        "l’école, d’été, dell’età, qu’étant",
    ] {
        let text = format!("{text}\n");
        assert_eq!(exact(&text, "windows-1252"), decode(encoded(&text, "windows-1252")), "{text}");
    }
}

/// `»` ごとに前を初めから探すと、2 乗の時間が掛かる。
#[test]
fn many_quotation_marks_take_time_in_proportion() {
    let text = "oui ".repeat(200_000) + "«oui»" + &" oui»".repeat(200_000) + "\n";
    let bytes = encoded(&text, "windows-1252");
    let read = stopwatch::within(Duration::from_secs(2), || decode(bytes));
    assert_eq!(read.encoding, "windows-1252");
    // 開いていない `»` は、半角のカナ
    assert_eq!(decode(encoded("oui» «oui\n", "windows-1252")).encoding, "shift_jis");
}

/// かなも句読点も無い、短い日本語。
#[test]
fn short_japanese_words_are_not_western() {
    for text in [
        // `定` は `’è` とも読める
        "a定a",
        "data定data",
        "Windows版",
        "API仕様 v2",
        "Excel用",
        "三v2",
        "佐藤,鈴木,田中",
        "東京 大阪",
        "ﾃｽﾄ ﾃﾞｰﾀ",
        "data ﾜﾅ",
        "鑚",
        "Excel傔",
        "README万TXT",
        "Grﾜe",
        "Excel､",
        "Windowsﾀ",
        "Cｶﾅ",
        "Windows地方 data値 x知",
        "N値\n12\n15",
        "N値,t値\n3,4",
        "C値",
        "D地",
        "API知",
        "C段",
        "D段,N置",
        "Windows段v2",
        "Windows段a",
        "n弾 l誕",
        "DATA男",
    ] {
        for name in ["shift_jis", "euc-jp"] {
            if (text, name) == ("Excel傔", "euc-jp") {
                continue; // 補助の漢字は、英単語に付いていると決め手が無い
            }
            let d = decode(encoded(&format!("{text}\n"), name));
            assert!(["shift_jis", "euc-jp"].contains(&&*d.encoding), "{name} {text}: {d:?}");
        }
    }
}

/// 途中で切れた UTF-16 を、切れていないものとして見せない。
#[test]
fn odd_utf16_is_reported() {
    let d = decode(b"\xFF\xFEa\0b\0c".to_vec());
    assert!(d.content.starts_with("ab") && d.lossy);
    let d = decode(b"\xFF\xFE\0\0a\0".to_vec());
    assert_eq!((d.content.as_str(), d.lossy), ("\0a", false));
}

/// 傷んだ日本語を、読める別の言葉とみなさない。化けたまま打てるより、読めて、傷んでいると分かる方がよい。
#[test]
fn damaged_japanese_stays_japanese() {
    let text = "これは日本語の文章です。エラーが出たら、もう一度試してください。\n";
    for name in ["shift_jis", "euc-jp"] {
        let whole = encoded(text, name);
        let ascii = b"2027-01-01 INFO started\n".repeat(12_000);
        assert!(ascii.len() > 256 * 1024);
        // 途中で切れたもの、壊れた 1 バイト、外字
        let cut = whole[..whole.len() - 4].to_vec();
        let broken = [&whole[..], b"\xFF ok\n"].concat();
        let own = [&whole[..], if name == "shift_jis" { b"\xF0\x40" } else { b"\xA9\xFE" }, &whole].concat();
        for (i, bytes) in [cut, broken, own, whole].into_iter().enumerate() {
            // 判定に使う所が、すべて半角のこともある
            for head in [&b""[..], &ascii] {
                let d = decode([head, &bytes].concat());
                assert_eq!((d.encoding.as_str(), d.lossy), (name, i < 3), "{i} {}", head.len());
                assert!(d.content.contains("これは日本語"), "{i}");
            }
        }
    }
}

/// 判定に使う所の切れ目が文字の途中に当たっても、傷んでいるとは見なさない。
#[test]
fn the_end_of_the_sample_may_cut_a_letter() {
    for name in ["shift_jis", "euc-jp"] {
        for shift in 0..3 {
            let text = "a".repeat(shift) + &"これは日本語の文章です。".repeat(20_000);
            let d = decode(encoded(&text, name));
            assert_eq!((d.encoding.as_str(), d.lossy), (name, false), "{shift}");
        }
    }
}
