//! 文書に置く絵。中身は OS にも UI にも依らないバイト列で、大きさだけを読む。

use std::borrow::Cow;
use std::sync::Arc;

use constants::preview::{MAX_PICTURE_BYTES, MAX_PICTURE_PIXELS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFormat {
    Svg,
    Png,
    Jpeg,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub format: PictureFormat,
    pub bytes: Arc<[u8]>,
    /// 縮めないときの大きさ (論理 px)。どちらも 0 より大きい。
    pub width: f32,
    pub height: f32,
}

impl Picture {
    /// 描けないもの、大きすぎるものは `None`。SVG からは、外のファイルを指すものを除く。
    pub fn read(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_PICTURE_BYTES {
            return None;
        }
        let raster = png(bytes).map(|size| (PictureFormat::Png, size));
        if let Some((format, (width, height))) = raster.or_else(|| Some((PictureFormat::Jpeg, jpeg(bytes)?)))
        {
            let is_drawable =
                width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_PICTURE_PIXELS;
            return is_drawable.then(|| Self {
                format,
                bytes: bytes.into(),
                width: width as f32,
                height: height as f32,
            });
        }
        let svg = without_outside(std::str::from_utf8(bytes).ok()?)?;
        let (width, height) = svg_size(&svg)?;
        Some(Self { format: PictureFormat::Svg, bytes: svg.as_bytes().into(), width, height })
    }
}

fn number<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at + N)?.try_into().ok()
}

fn png(bytes: &[u8]) -> Option<(u32, u32)> {
    let is_png = bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16)? == b"IHDR";
    let side = |at| Some(u32::from_be_bytes(number(bytes, at)?));
    is_png.then(|| Some((side(16)?, side(20)?)))?
}

fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    bytes.starts_with(&[0xff, 0xd8]).then_some(())?;
    let mut at = 2;
    loop {
        let [0xff, kind] = number(bytes, at)? else { return None };
        if kind == 0xff {
            at += 1;
            continue;
        }
        let side = |from| Some(u32::from(u16::from_be_bytes(number(bytes, from)?)));
        // 絵の大きさを書いた区切り。`C4` `C8` `CC` は別のもの
        if matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
            return Some((side(at + 7)?, side(at + 5)?));
        }
        at += 2 + usize::from(u16::from_be_bytes(number(bytes, at + 2)?)).max(2);
    }
}

/// 属性の値を引用符ごと。`text` は `=` の前から。
fn quoted(text: &str) -> Option<&str> {
    let value = text.trim_start().strip_prefix('=')?.trim_start();
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let end = value[1..].find(quote)? + 2;
    Some(&value[..end])
}

/// 描くだけで外のファイルに触らない SVG にする。
///
/// 描く側は `<image href>` に書かれた場所をそのまま読みに行く。`\\host\…` なら、開いただけで相手の PC に名乗ってしまう。
/// 要素ごとには分けず、文書の中と、埋め込んだ絵のほかを指す `href` をすべて除く。
fn without_outside(svg: &str) -> Option<Cow<'_, str>> {
    const HREF: &str = "href";
    // 実体の宣言があると、下で見る文字と、読まれる文字が違ってくる
    if svg.contains("<!ENTITY") {
        return None;
    }
    let is_inside = |value: &str| {
        let value = &value[1..];
        let embedded = ["png", "jpeg", "jpg", "gif", "webp"];
        let is_embedded = |kind: &str| value.strip_prefix(kind).is_some_and(|v| v.starts_with([';', ',']));
        value.starts_with('#') || embedded.iter().any(|kind| is_embedded(&format!("data:image/{kind}")))
    };
    let (mut kept, mut from, mut at) = (String::new(), 0, 0);
    while let Some(found) = svg[at..].find(HREF).map(|i| at + i) {
        at = found + HREF.len();
        let Some(value) = quoted(&svg[at..]).filter(|value| !is_inside(value)) else { continue };
        // 名前だけを残すと書き方の誤りになるので、`xlink:` のような頭から除く
        let is_name = |c: char| c.is_alphanumeric() || matches!(c, ':' | '-' | '_' | '.');
        let start = svg[..found].trim_end_matches(is_name).len();
        kept.push_str(&svg[from..start.max(from)]);
        at = value.as_ptr() as usize - svg.as_ptr() as usize + value.len();
        from = at;
    }
    if from == 0 {
        return Some(svg.into());
    }
    kept.push_str(&svg[from..]);
    Some(kept.into())
}

/// 根の要素に書かれた大きさ。無ければ、描く範囲の大きさ。
fn svg_size(svg: &str) -> Option<(f32, f32)> {
    let start = svg.find("<svg")? + "<svg".len();
    let mut end = start;
    let mut quote = None;
    for c in svg[start..].chars() {
        match (quote, c) {
            (None, '>') => break,
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            _ => {}
        }
        end += c.len_utf8();
    }
    let tag = &svg[start..end];
    let value = |name: &str| {
        let is_name = |at: usize| tag[..at].ends_with(|c: char| c.is_whitespace() || matches!(c, '"' | '\''));
        let mut found = tag.match_indices(name).filter(|(at, _)| is_name(*at));
        found.find_map(|(at, _)| quoted(&tag[at + name.len()..])).map(|v| &v[1..v.len() - 1])
    };
    let side = |name| value(name)?.trim().trim_end_matches("px").parse::<f32>().ok();
    let inner = value("viewBox").and_then(|v| {
        let v: Vec<f32> =
            v.split([' ', ',']).filter(|n| !n.is_empty()).filter_map(|n| n.parse().ok()).collect();
        Some((*v.get(2)?, *v.get(3)?))
    });
    let size = match (side("width"), side("height"), inner) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some((iw, ih))) => (w, w * ih / iw),
        (None, Some(h), Some((iw, ih))) => (h * iw / ih, h),
        (None, None, Some(inner)) => inner,
        _ => return None,
    };
    let is_side = |side: f32| side.is_finite() && side > 0.;
    (is_side(size.0) && is_side(size.1)).then_some(size)
}
