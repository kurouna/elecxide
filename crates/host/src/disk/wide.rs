//! 1 文字を 2 バイトか 4 バイトで書く、UTF-16 と UTF-32。

use super::codec::BOMS;

/// 片側のバイトの何 % が NUL なら、UTF-16 とみなすか。日本語の混じったものも見分けられる割合。
const NUL_PERCENT: usize = 30;

/// UTF-32 の 1 文字の、バイトの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Little,
    Big,
}

impl Order {
    pub(super) fn of(name: &str) -> Option<Self> {
        match name {
            "utf-32le" => Some(Self::Little),
            "utf-32be" => Some(Self::Big),
            _ => None,
        }
    }

    /// 読めない所は U+FFFD にして、そのことも返す。
    pub(super) fn decode(self, bytes: &[u8]) -> (String, bool) {
        let (units, rest) = bytes.as_chunks();
        let mut is_broken = !rest.is_empty();
        let mut read = |unit: &[u8; 4]| {
            let c = self.letter(*unit);
            is_broken |= c.is_none();
            c.unwrap_or(char::REPLACEMENT_CHARACTER)
        };
        let mut content: String = units.iter().map(&mut read).collect();
        if !rest.is_empty() {
            content.push(char::REPLACEMENT_CHARACTER);
        }
        (content, is_broken)
    }

    pub(super) fn encode(self, c: char) -> [u8; 4] {
        match self {
            Self::Little => u32::from(c).to_le_bytes(),
            Self::Big => u32::from(c).to_be_bytes(),
        }
    }

    fn letter(self, unit: [u8; 4]) -> Option<char> {
        char::from_u32(match self {
            Self::Little => u32::from_le_bytes(unit),
            Self::Big => u32::from_be_bytes(unit),
        })
    }

    /// どの 4 バイトも文章に使う文字で、半分は U+10000 より前か。そこを見ないと、短い UTF-16 を取り違える。`ナ\r` は U+D30CA とも読める。
    fn fits(self, units: &[[u8; 4]]) -> bool {
        let mut common = 0;
        let are_letters = units.iter().all(|unit| {
            let c = self.letter(*unit);
            common += usize::from(c.is_some_and(|c| c.len_utf16() == 1));
            c.is_some_and(|c| c >= ' ' || matches!(c, '\t' | '\n' | '\x0b' | '\x0c' | '\r' | '\x1b'))
        });
        // `ab` の後を NUL で埋めたものも、U+6261 と読めてしまう。半角の文字が 1 つも無く、半角の並びとも読めるものは決めない
        let has_ascii = || units.iter().any(|unit| self.letter(*unit).is_some_and(|c| c.is_ascii()));
        let is_padded = || str::from_utf8(units.as_flattened()).is_ok() && !has_ascii();
        are_letters && common * 2 >= units.len() && !is_padded()
    }
}

/// BOM の無い UTF-16 か UTF-32 らしければ、その名前。
pub(super) fn guess(bytes: &[u8]) -> Option<&'static str> {
    if !bytes.contains(&0) {
        return None;
    }
    // UTF-32 の NUL の並びは、UTF-16 らしくも見える
    utf32(bytes).or_else(|| utf16(bytes))
}

/// 先頭の部分だけを見て、UTF-16 か UTF-32 らしいか。
pub(super) fn is_wide(head: &[u8]) -> bool {
    let has_bom = BOMS.iter().any(|(bom, name)| !name.starts_with("utf-8") && head.starts_with(bom));
    has_bom || guess(&head[..head.len() / 4 * 4]).is_some() || guess(&head[..head.len() / 2 * 2]).is_some()
}

fn utf32(bytes: &[u8]) -> Option<&'static str> {
    let (units, rest) = bytes.as_chunks();
    if units.is_empty() || !rest.is_empty() {
        return None;
    }
    match [Order::Little, Order::Big].map(|order| order.fits(units)) {
        [true, false] => Some("utf-32le"),
        [false, true] => Some("utf-32be"),
        _ => None,
    }
}

/// 半角文字の多い UTF-16 は、片側のバイトに NUL が並ぶ。
fn utf16(bytes: &[u8]) -> Option<&'static str> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let count = |odd: usize| bytes.iter().skip(odd).step_by(2).filter(|b| **b == 0).count();
    let (even, odd) = (count(0), count(1));
    let enough = |n: usize| n * 100 >= bytes.len() / 2 * NUL_PERCENT;
    match () {
        () if enough(odd) && odd > even => Some("utf-16le"),
        () if enough(even) && even > odd => Some("utf-16be"),
        () => None,
    }
}
