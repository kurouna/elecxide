//! 写真などの、頭に書かれた大きさ。画素は開かない。

use constants::preview::{MAX_PICTURE_PIXELS, MAX_PICTURE_SIDE};

use super::PictureFormat;

/// 画素に開いてよい大きさのものだけの、種類と大きさ。
pub(super) fn drawable(bytes: &[u8]) -> Option<(PictureFormat, (u32, u32))> {
    head(bytes).filter(|(_, (width, height))| {
        [width, height].iter().all(|side| (1..=MAX_PICTURE_SIDE).contains(*side))
            && u64::from(*width) * u64::from(*height) <= MAX_PICTURE_PIXELS
    })
}

/// 種類と、起こした後の幅と高さ。知らないもの、頭が足りないもの、動く WebP は `None`。
pub(super) fn head(bytes: &[u8]) -> Option<(PictureFormat, (u32, u32))> {
    None.or_else(|| Some((PictureFormat::Png, png(bytes)?)))
        .or_else(|| Some((PictureFormat::Jpeg, jpeg(bytes)?)))
        .or_else(|| Some((PictureFormat::Gif, gif(bytes)?)))
        .or_else(|| Some((PictureFormat::Webp, webp(bytes)?)))
}

fn number<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn little(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(number(bytes, at)?)))
}

fn png(bytes: &[u8]) -> Option<(u32, u32)> {
    let is_png = bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16)? == b"IHDR";
    let side = |at| Some(u32::from_be_bytes(number(bytes, at)?));
    is_png.then(|| Some((side(16)?, side(20)?)))?
}

fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    bytes.starts_with(&[0xff, 0xd8]).then_some(())?;
    let (mut at, mut is_turned) = (2, false);
    loop {
        let [0xff, kind] = number(bytes, at)? else { return None };
        match kind {
            // 区切りの前の詰め物
            0xff => {
                at += 1;
                continue;
            }
            // 長さを持たない区切り
            0x01 | 0xd0..=0xd8 => {
                at += 2;
                continue;
            }
            // 大きさより先に、画素か絵の終わりが来た。`00` は区切りではない
            0x00 | 0xd9 | 0xda => return None,
            _ => {}
        }
        let side = |from| Some(u32::from(u16::from_be_bytes(number(bytes, from)?)));
        // 絵の大きさを書いた区切り。`C4` `C8` `CC` は別のもの
        if matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
            let (height, width) = (side(at + 5)?, side(at + 7)?);
            return Some(if is_turned { (height, width) } else { (width, height) });
        }
        let len = side(at + 2)?.max(2) as usize;
        if kind == 0xe1 {
            is_turned |= bytes.get(at + 4..at + 2 + len).is_some_and(|exif| lies_down(exif) == Some(true));
        }
        at += 2 + len;
    }
}

/// カメラを横にして撮ったか。描く側が起こすので、幅と高さが入れ替わる。
fn lies_down(exif: &[u8]) -> Option<bool> {
    const ORIENTATION: u16 = 0x0112;
    let tiff = exif.strip_prefix(b"Exif\0\0")?;
    let is_little = tiff.starts_with(b"II");
    let short = |at| {
        let two = number(tiff, at)?;
        Some(if is_little { u16::from_le_bytes(two) } else { u16::from_be_bytes(two) })
    };
    let four = number(tiff, 4)?;
    let table = if is_little { u32::from_le_bytes(four) } else { u32::from_be_bytes(four) } as usize;
    let entries = (0..usize::from(short(table)?)).map(|n| table + 2 + n * 12);
    let entry = entries.into_iter().find(|at| short(*at) == Some(ORIENTATION))?;
    Some(matches!(short(entry + 8)?, 5..=8))
}

fn gif(bytes: &[u8]) -> Option<(u32, u32)> {
    let is_gif = bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a");
    is_gif.then(|| Some((little(bytes, 6)?, little(bytes, 8)?)))?
}

fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    const ANIMATED: u8 = 0x02;
    (bytes.starts_with(b"RIFF") && bytes.get(8..12)? == b"WEBP").then_some(())?;
    let three = |at| {
        let [a, b, c] = number(bytes, at)?;
        Some(u32::from_le_bytes([a, b, c, 0]) + 1)
    };
    match bytes.get(12..16)? {
        b"VP8 " if bytes.get(23..26)? == [0x9d, 0x01, 0x2a] => {
            Some((little(bytes, 26)? & 0x3fff, little(bytes, 28)? & 0x3fff))
        }
        b"VP8L" if *bytes.get(20)? == 0x2f => {
            let sides = u32::from_le_bytes(number(bytes, 21)?);
            Some(((sides & 0x3fff) + 1, (sides >> 14 & 0x3fff) + 1))
        }
        b"VP8X" if bytes.get(20)? & ANIMATED == 0 => Some((three(24)?, three(27)?)),
        _ => None,
    }
}

/// GIF の、最初のコマまで。描く側は、渡したコマをすべて画素に開いてしまう。そこまで届いていなければ `None`。
pub fn first_frame(bytes: &[u8]) -> Option<Vec<u8>> {
    Some([&bytes[..end_of_first(bytes)?], b"\x3b"].concat())
}

/// 最初のコマの終わり。
fn end_of_first(bytes: &[u8]) -> Option<usize> {
    // 色の表の大きさは、印の下の 3 桁に書いてある
    let table = |flags: u8| if flags & 0x80 == 0 { 0 } else { 3 << ((flags & 7) + 1) };
    // 長さの付いたかたまりの並び。長さ 0 で終わる
    let after_parts = |mut at: usize| loop {
        match *bytes.get(at)? {
            0 => return Some(at + 1),
            len => at += 1 + usize::from(len),
        }
    };
    let mut at = 13 + table(*bytes.get(10)?);
    loop {
        match *bytes.get(at)? {
            0x21 => at = after_parts(at + 2)?,
            0x2c => {
                let end = after_parts(at + 10 + table(*bytes.get(at + 9)?) + 1)?;
                return (end <= bytes.len()).then_some(end);
            }
            _ => return None,
        }
    }
}
