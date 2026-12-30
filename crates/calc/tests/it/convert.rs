//! 元: elecxzy `utils/calc/convert.test.ts`。

use calc::{Base, convert, evaluate};
use proptest::prelude::*;

use crate::apply;

fn to(base: Base, text: &str) -> String {
    apply(text, &convert(text, base).edits)
}

fn hex(text: &str) -> String {
    to(Base::Hexadecimal, text)
}

#[test]
fn whole_numbers_are_written_in_another_base() {
    assert_eq!(hex("mask = 255, shift = 8;"), "mask = 0xFF, shift = 0x8;");
    assert_eq!(to(Base::Binary, "0xff"), "0b11111111");
    assert_eq!(to(Base::Binary, "255"), "0b11111111");
    assert_eq!(to(Base::Binary, "(-16)"), "(-0b10000)");
    assert_eq!(to(Base::Decimal, "0o17"), "15");
    assert_eq!(hex("255"), "0xFF");
    assert_eq!(hex("0b1010"), "0xA");
    assert_eq!(hex("１６"), "0x10");
    assert_eq!(hex("10\n20\n30"), "0xA\n0x14\n0x1E");
    assert_eq!(hex("0xFF and 16"), "0xFF and 0x10");
    assert_eq!(hex("個数 16 個😀"), "個数 0x10 個😀");
    let text = "個数　16、予備　32\n合計（内訳）　48";
    assert_eq!(hex(text), "個数　0x10、予備　0x20\n合計（内訳）　0x30");
    assert_eq!(to(Base::Octal, "255"), "0o377");
    assert_eq!(to(Base::Decimal, "0xFF 0b11 0o7"), "255 3 7");
    assert_eq!(hex("-255 (-16) 0"), "-0xFF (-0x10) 0x0");
    assert_eq!(hex("個数　１６、予備　32（内訳）　48😀"), "個数　0x10、予備　0x20（内訳）　0x30😀");
}

#[test]
fn the_sign_comes_before_the_prefix() {
    for (base, value, written) in [
        (Base::Hexadecimal, 255, "0xFF"),
        (Base::Binary, 255, "0b11111111"),
        (Base::Octal, 255, "0o377"),
        (Base::Decimal, 255, "255"),
        (Base::Hexadecimal, -255, "-0xFF"),
        (Base::Binary, -10, "-0b1010"),
        (Base::Decimal, -7, "-7"),
        (Base::Hexadecimal, 0, "0x0"),
        (Base::Decimal, 0, "0"),
    ] {
        assert_eq!(base.write(value), written);
    }
}

#[test]
fn a_signed_number_comes_back_from_every_base() {
    assert_eq!(to(Base::Decimal, "-0xFF"), "-255");
    assert_eq!(to(Base::Decimal, "(-0b10000)"), "(-16)");
    assert_eq!(to(Base::Decimal, "5-0xFF"), "5-255");
    for base in Base::ALL {
        for text in ["-255", "(-16)", "-7 と -8"] {
            assert_eq!(to(Base::Decimal, &to(base, text)), text, "{base:?}");
        }
    }
}

#[test]
fn numbers_already_in_the_base_are_not_edited() {
    let done = convert("0xFF and 16", Base::Hexadecimal);
    assert_eq!(done.edits.len(), 1);
    assert_eq!(convert("hello 0xFF", Base::Hexadecimal).edits, []);
}

#[test]
fn parts_of_other_numbers_and_names_are_left_alone() {
    for text in [
        "1.5 and 2.25",
        "価格 10.5 円",
        "utf8 item2 x1 a_1",
        "1,234",
        "12,345,678",
        "1e3",
        "3百万",
        "1万2千",
        "0xZZ",
        "1.",
        "5千円",
        "hello world",
        "メモ：単価（税込）　1.5 倍、原価　2.25 倍",
    ] {
        assert_eq!(hex(text), text);
    }
    assert_eq!(hex("const utf8 = 16;"), "const utf8 = 0x10;");
    assert_eq!(hex("3百万 と 12"), "3百万 と 0xC");
    assert_eq!(hex("百 3"), "百 0x3");
    assert_eq!(hex("3 百万"), "0x3 百万");
    assert_eq!(hex("3百万 と 12 百 3 3 百万"), "3百万 と 0xC 百 0x3 0x3 百万");
}

#[test]
fn numbers_too_large_to_be_exact_are_skipped() {
    let done = convert("16 9007199254740993", Base::Hexadecimal);
    assert_eq!((done.edits.len(), done.skipped), (1, 1));
}

fn base() -> impl Strategy<Value = Base> {
    prop::sample::select(Base::ALL.to_vec())
}

proptest! {
    #[test]
    fn a_converted_number_keeps_its_value(n in -1_000_000i64..1_000_000, base in base()) {
        prop_assert_eq!(evaluate(&base.write(n), None), Ok(n as f64));
        let once = to(base, &n.to_string());
        prop_assert_eq!(to(Base::Decimal, &once), n.to_string());
    }

    #[test]
    fn every_number_in_a_row_is_converted_once(
        xs in prop::collection::vec(-99_999i64..99_999, 1..12),
        base in base(),
    ) {
        let text: Vec<_> = xs.iter().map(i64::to_string).collect();
        let once = to(base, &text.join(" "));
        let expected: Vec<_> = xs.iter().map(|x| base.write(*x)).collect();
        prop_assert_eq!(&once, &expected.join(" "));
        prop_assert_eq!(convert(&once, base).edits, []);
    }

    #[test]
    fn text_without_digits_is_never_touched(text in "[^0-9０-９]{0,80}", base in base()) {
        prop_assert_eq!(convert(&text, base).edits, []);
    }

    #[test]
    fn any_text_can_be_converted(text in prop_oneof![".{0,80}", "[0-9xXbo,.a ()百-]{0,40}"], base in base()) {
        _ = to(base, &text);
    }
}
