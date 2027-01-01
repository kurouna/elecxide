//! バイト列と文字列の間の変換。元の本文に戻せない読み方をしたら `lossy` で知らせる。

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use constants::files::{MAX_REPORTED, UTF8};
use encoding_rs::{EncoderResult, Encoding, ISO_2022_JP, UTF_8, UTF_16BE, UTF_16LE};

use super::wide::Order;
use super::{latin, wide};

const UTF8_BOM: &str = "utf-8-with-signature";

/// BOM と、それが付いた文字コードの名前。UTF-32LE のものは UTF-16LE のもので始まるので、先に見る。
pub(super) const BOMS: &[(&[u8], &str)] = &[
    (b"\xEF\xBB\xBF", UTF8_BOM),
    (b"\xFF\xFE\0\0", "utf-32le-with-signature"),
    (b"\0\0\xFE\xFF", "utf-32be-with-signature"),
    (b"\xFF\xFE", "utf-16le-with-signature"),
    (b"\xFE\xFF", "utf-16be-with-signature"),
];

/// 西欧の言葉の文字コード。
const WESTERN: &str = "windows-1252";
/// 判定に使う先頭の量。
const DETECT_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub content: String,
    pub encoding: String,
    pub lossy: bool,
}

/// 読み書きのしかた。UTF-32 は、ウェブの決まりに無いので、`encoding_rs` には無い。
#[derive(Clone, Copy)]
enum Form {
    Utf32(Order),
    Web(&'static Encoding),
}

impl Form {
    /// 読めない所は U+FFFD にして、そのことも返す。
    fn read(self, bytes: &[u8]) -> (String, bool) {
        match self {
            Self::Utf32(order) => order.decode(bytes),
            Self::Web(encoding) => {
                let (content, is_broken) = encoding.decode_without_bom_handling(bytes);
                (content.into_owned(), is_broken)
            }
        }
    }

    /// どの文字も書ける。傷みなく読めたなら、書き戻すと必ず同じものになる。
    fn is_unicode(self) -> bool {
        matches!(self, Self::Utf32(_))
            || matches!(self, Self::Web(e) if [UTF_8, UTF_16LE, UTF_16BE].contains(&e))
    }

    /// 1 バイトの文字コードは、何でも読めてしまう。
    fn is_single_byte(self) -> bool {
        matches!(self, Self::Web(encoding) if encoding.is_single_byte())
    }
}

/// 名前から、BOM の有無と文字コードを引く。
fn lookup(name: &str) -> Option<(&'static [u8], Form)> {
    let bom = BOMS.iter().find(|(_, n)| *n == name).map_or(&b""[..], |(b, _)| b);
    let label = name.strip_suffix("-with-signature").unwrap_or(name);
    let form = Order::of(label).map(Form::Utf32);
    Some((bom, form.or_else(|| Encoding::for_label(label.as_bytes()).map(Form::Web))?))
}

pub fn decode(bytes: Vec<u8>) -> Decoded {
    // NUL で始まる UTF-16LE の初めは、UTF-32LE の BOM と同じ。少し傷んだだけの UTF-32 は、UTF-16 とも読めてしまう
    let has_bom = BOMS.iter().filter(|(bom, _)| bytes.starts_with(bom));
    let mut read = has_bom.map(|(bom, name)| decode_as(&bytes, bom.len(), name));
    if let Some(first) = read.next() {
        // 傷んだ UTF-32 を UTF-16 として読むと、NUL だらけの、傷んでいない文に見える
        let is_text = |other: &Decoded| !other.lossy && !other.content.chars().skip(1).any(|c| c == '\0');
        let other = if is_mostly_broken(&first) { read.find(is_text) } else { None };
        return other.unwrap_or(first);
    }
    if bytes.contains(&0x1B) && !bytes.iter().any(|b| *b >= 0x80) {
        let (_, broken) = ISO_2022_JP.decode_without_bom_handling(&bytes);
        // 端末の色の指定のような、ただの ASCII の列と見分ける
        if !broken && [&b"\x1B$B"[..], b"\x1B$@"].iter().any(|e| bytes.windows(3).any(|w| w == *e)) {
            return decode_as(&bytes, 0, "iso-2022-jp");
        }
    }
    let bytes = match String::from_utf8(bytes) {
        Ok(content) => match wide::guess(content.as_bytes()) {
            Some(name) => return decode_as(content.as_bytes(), 0, name),
            None => return Decoded { content, encoding: UTF8.into(), lossy: false },
        },
        Err(e) => e.into_bytes(),
    };
    if let Some(name) = wide::guess(&bytes) {
        return decode_as(&bytes, 0, name);
    }
    if is_mostly_utf8(&bytes) {
        return decode_as(&bytes, 0, UTF8);
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    // 先頭だけを見るときは、文字の途中で切れていてもよい
    detector.feed(&bytes[..bytes.len().min(DETECT_BYTES)], bytes.len() <= DETECT_BYTES);
    let read = |country: Option<&[u8]>| {
        let guessed = detector.guess(country, Utf8Detection::Deny);
        decode_as(&bytes, 0, &guessed.name().to_ascii_lowercase())
    };
    // 手がかりが少ないときは日本語とみなす。ただし、日本語として読めなければ、ほかのものにする。
    // ラテン文字は西欧のものとみなす。中欧のもの (windows-1250) とは、文字が少し違うだけで見分けにくい
    let japanese = read(Some(b"jp"));
    let is_trusted =
        |d: &Decoded| !d.lossy && lookup(&d.encoding).is_some_and(|(_, form)| !form.is_single_byte());
    if is_trusted(&japanese) {
        let western = latin::is_western(&bytes, &japanese.encoding).then(|| decode_as(&bytes, 0, WESTERN));
        return western.filter(|western| !western.lossy).unwrap_or(japanese);
    }
    // 1 バイトの文字コードは何でも読めてしまうので、読めたことは、合っている証しにならない。
    // 傷んだものと、見当を付けた所に日本語が無かったものは、全体を読んで確かめる
    let mut others = ["shift_jis", "euc-jp"].into_iter().map(|name| decode_as(&bytes, 0, name));
    let is_japanese =
        |d: &Decoded| is_mostly_japanese(d) || (!d.lossy && latin::is_euc_japanese(&bytes, &d.encoding));
    if let Some(found) = others.find(is_japanese) {
        return found;
    }
    if !japanese.lossy {
        return japanese;
    }
    Some(read(Some(b"fr"))).filter(|other| !other.lossy).unwrap_or(japanese)
}

fn is_mostly_broken(read: &Decoded) -> bool {
    let broken = read.content.chars().filter(|c| *c == char::REPLACEMENT_CHARACTER).count();
    read.lossy && broken * 2 >= read.content.chars().count()
}

/// 壊れた所があっても、日本語の文か。ほかの言葉の文をむりに読むと、漢字と半角のカナは現れても、全角のかなは続かない。
fn is_mostly_japanese(read: &Decoded) -> bool {
    let count = |of: fn(&char) -> bool| read.content.chars().filter(of).count();
    let kana = count(|c| matches!(c, 'ぁ'..='ヺ'));
    let (wide, broken) = (count(|c| !c.is_ascii()), count(|c| *c == char::REPLACEMENT_CHARACTER));
    kana >= 2 && kana >= 2 * broken && kana * 4 >= wide
}

fn decode_as(bytes: &[u8], skip: usize, name: &str) -> Decoded {
    let form = lookup(name).map_or(Form::Web(UTF_8), |(_, form)| form);
    let (content, broken) = form.read(&bytes[skip..]);
    if form.is_unicode() {
        // 確かめるために書き戻すと、大きいファイルでは何倍ものメモリが要る
        return Decoded { content, encoding: name.to_owned(), lossy: broken };
    }
    // Shift_JIS には、2 つのコードを持つ文字がある。書くと標準の方にそろうが、本文は変わらない
    let is_kept = |written: Vec<u8>| {
        written == bytes || written.len() == bytes.len() && form.read(&written[skip..]).0 == content
    };
    let lossy = broken || !encode(std::iter::once(&*content), name).is_ok_and(is_kept);
    Decoded { content, encoding: name.to_owned(), lossy }
}

/// 一部だけ壊れた UTF-8。別の文字コードと取り違えると、全体が化ける。
fn is_mostly_utf8(bytes: &[u8]) -> bool {
    let (mut multi, mut invalid) = (0, 0);
    for chunk in bytes.utf8_chunks() {
        multi += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        invalid += usize::from(!chunk.invalid().is_empty());
    }
    multi >= 2 && multi >= 2 * invalid
}

/// 書けない文字があれば、その文字を返す。
pub fn encode<'a>(chunks: impl Iterator<Item = &'a str>, name: &str) -> Result<Vec<u8>, Vec<char>> {
    let (bom, form) = lookup(name).unwrap_or((b"", Form::Web(UTF_8)));
    let mut out = bom.to_vec();
    let encoding = match form {
        Form::Web(encoding) => encoding,
        Form::Utf32(order) => {
            chunks.for_each(|s| out.extend(s.chars().flat_map(|c| order.encode(c))));
            return Ok(out);
        }
    };
    if encoding == UTF_8 {
        chunks.for_each(|s| out.extend_from_slice(s.as_bytes()));
        return Ok(out);
    }
    if encoding == UTF_16LE || encoding == UTF_16BE {
        let to_bytes = if encoding == UTF_16LE { u16::to_le_bytes } else { u16::to_be_bytes };
        chunks.for_each(|s| out.extend(s.encode_utf16().flat_map(to_bytes)));
        return Ok(out);
    }
    let mut encoder = encoding.new_encoder();
    let mut bad = Vec::new();
    let mut chunks = chunks.peekable();
    while let Some(mut s) = chunks.next() {
        let last = chunks.peek().is_none();
        loop {
            out.reserve(
                encoder.max_buffer_length_from_utf8_without_replacement(s.len()).unwrap_or(s.len()) + 16,
            );
            let (result, read) = encoder.encode_from_utf8_to_vec_without_replacement(s, &mut out, last);
            s = &s[read..];
            match result {
                EncoderResult::InputEmpty => break,
                EncoderResult::OutputFull => {}
                EncoderResult::Unmappable(c) => {
                    if report(&mut bad, c) {
                        return Err(bad);
                    }
                }
            }
        }
    }
    if bad.is_empty() { Ok(out) } else { Err(bad) }
}

/// 書けない文字を、知らせるものに加える。もう十分なら真。
pub(crate) fn report(bad: &mut Vec<char>, c: char) -> bool {
    if !bad.contains(&c) {
        bad.push(c);
    }
    bad.len() >= MAX_REPORTED
}
