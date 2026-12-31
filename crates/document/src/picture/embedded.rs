//! 文字として書き込まれた絵 (`data:image/png;base64,…`)。

use constants::preview::PICTURE_HEAD_BYTES;

use super::{Picture, raster};

impl Picture {
    /// 画像のある所に、画像そのものが書いてあるか。
    pub fn is_embedded(source: &str) -> bool {
        without_case(source, "data:").is_some()
    }

    /// `is_embedded` のもの。
    pub fn embedded(source: &str) -> Option<Self> {
        Self::read(&base64(parts(source)?.1)?)
    }

    /// 文書に書き込む形にする。`kind` は `image/png` など。
    pub fn embed(kind: &str, bytes: &[u8]) -> String {
        const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut url = format!("data:{kind};base64,");
        for three in bytes.chunks(3) {
            let held = (0..3).fold(0, |held, i| held << 8 | usize::from(*three.get(i).unwrap_or(&0)));
            let letter = |i: usize| char::from(LETTERS[held >> (18 - 6 * i) & 0x3f]);
            url.extend((0..4).map(|i| if i <= three.len() { letter(i) } else { '=' }));
        }
        url
    }
}

/// 種類と、base64 で書かれた中身。
fn parts(url: &str) -> Option<(&str, &str)> {
    const MARK: &str = ";base64";
    let (kind, text) = without_case(url, "data:")?.split_once(',')?;
    let (kind, mark) = kind.split_at_checked(kind.len().checked_sub(MARK.len())?)?;
    mark.eq_ignore_ascii_case(MARK).then_some((kind, text))
}

/// 大文字と小文字を区別せずに、頭を除く。
fn without_case<'a>(text: &'a str, head: &str) -> Option<&'a str> {
    let (found, rest) = text.split_at_checked(head.len())?;
    found.eq_ignore_ascii_case(head).then_some(rest)
}

/// SVG の中に書き込まれた、画素に開いてよい写真か。
///
/// 描く側は、小さく見せるものも元の大きさで開く。数 KB の PNG が何 GB にもなるので、頭に書かれた大きさを確かめる。
pub(super) fn is_drawable(url: &str) -> bool {
    head(url).is_some_and(|head| raster::drawable(&head).is_some())
}

fn head(url: &str) -> Option<Vec<u8>> {
    /// 折り返しを、文字参照で書く道具がある。
    const BREAKS: [&str; 6] = ["&#10;", "&#xA;", "&#xa;", "&#13;", "&#xD;", "&#xd;"];
    const MOST: usize = PICTURE_HEAD_BYTES / 3 * 4;
    let (kind, text) = parts(url)?;
    let kind = kind.to_ascii_lowercase();
    let is_photo =
        ["png", "jpeg", "jpg", "gif", "webp"].contains(&kind.split(';').next()?.strip_prefix("image/")?);
    // 文字参照や `#` があると、描く側では、区切りの所が違ってくる
    if !is_photo || kind.contains(['&', '#']) {
        return None;
    }
    let head = if text.len() > MOST {
        let head = text.get(..MOST)?;
        // 途中で切れた文字参照を残さない
        head.rsplit_once('&').map_or(head, |(whole, _)| whole)
    } else {
        text
    };
    base64(&BREAKS.iter().fold(head.to_owned(), |head, mark| head.replace(mark, "")))
}

/// 途中の空白は読み飛ばす。終わりの `=` の後ろには、空白のほかは書けない。
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits, mut has_ended) = (0u32, 0, false);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let value = match c {
            b'=' => {
                has_ended = true;
                continue;
            }
            _ if has_ended => return None,
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}
