//! 文字として書き込まれた絵 (`data:image/png;base64,…`)。

use constants::preview::PICTURE_HEAD_BYTES;

use super::{Picture, raster};

impl Picture {
    /// `data:` の後ろ。
    pub fn embedded(data: &str) -> Option<Self> {
        let (_, text) = data.split_once(";base64,")?;
        Self::read(&base64(text)?)
    }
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
    let (kind, text) = url.strip_prefix("data:image/")?.split_once(";base64,")?;
    let is_photo = matches!(kind.split(';').next(), Some("png" | "jpeg" | "jpg" | "gif" | "webp"));
    // 文字参照や `#` があると、描く側では、区切りの所が違ってくる
    if !is_photo || kind.contains(['&', '#', ',']) {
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

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for c in text.trim_end_matches('=').bytes().filter(|c| !c.is_ascii_whitespace()) {
        let value = match c {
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
