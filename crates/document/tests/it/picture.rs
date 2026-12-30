//! 絵の大きさと、外を指すもの。

use document::{Picture, PictureFormat};
use proptest::prelude::*;

fn svg(rest: &str) -> Option<Picture> {
    Picture::read(format!("<?xml version=\"1.0\"?>\n<svg {rest}").as_bytes())
}

fn png(width: u32, height: u32) -> Vec<u8> {
    [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &width.to_be_bytes(), &height.to_be_bytes(), &[8, 6, 0, 0, 0]]
        .concat()
}

#[test]
fn sizes_are_read_from_the_head() {
    let size = |bytes: &[u8]| Picture::read(bytes).map(|p| (p.format, p.width, p.height));
    assert_eq!(size(&png(640, 480)), Some((PictureFormat::Png, 640., 480.)));
    // 先に説明の区切りがあり、`C4` は大きさではない
    let jpeg = b"\xff\xd8\xff\xe0\0\x04ab\xff\xc4\0\x03x\xff\xff\xc2\0\x0b\x08\x01\x02\x03\x04rest";
    assert_eq!(size(jpeg), Some((PictureFormat::Jpeg, 772., 258.)));
    for bytes in
        [&png(0, 5)[..], &png(60_000, 60_000), &png(1, 1)[..20], b"\xff\xd8", b"", b"GIF89a", b"text"]
    {
        assert_eq!(size(bytes), None, "{bytes:?}");
    }
}

#[test]
fn the_size_of_an_svg_is_that_of_its_root() {
    let size = |rest| svg(rest).map(|p| (p.width, p.height));
    assert_eq!(size("width='30' height=\"20px\"><rect width=\"9\"/></svg>"), Some((30., 20.)));
    assert_eq!(size("stroke-width='9' viewBox='0 0 300 200'/>"), Some((300., 200.)));
    assert_eq!(size("width='100%' viewBox='0,0,300,200'/>"), Some((300., 200.)));
    assert_eq!(size("width='30' viewBox='0 0 300 200'/>"), Some((30., 20.)));
    assert_eq!(size("a='>' height='30' viewBox='0 0 300 200'/>"), Some((45., 30.)));
    for rest in
        ["/>", "width='0' height='5'/>", "width='NaN' height='5'/>", "viewBox='0 0 0 0' width='1'/>", ""]
    {
        assert_eq!(size(rest), None, "{rest}");
    }
}

/// 描く側は、書かれた場所をそのまま読みに行く。
#[test]
fn a_picture_never_reaches_outside() {
    let read = |body: &str| {
        let picture = svg(&format!("width='1' height='1'>{body}</svg>"))?;
        Some(String::from_utf8(picture.bytes.to_vec()).expect("utf-8"))
    };
    let outside = [
        r"<image href='\\host\share\a.png' x='1'/>",
        r#"<image xlink:href="//host/a.png" x='1'/>"#,
        "<image href = 'C:/a.png' x='1'/>",
        "<image href\n=\n'file:///a.png' x='1'/>",
        "<image x='1' href='&#92;&#92;host/a.png'/>",
        "<feImage ns:href='https://example.com/a.png' x='1'/>",
        "<image href='data:image/svg+xml;base64,AAAA' x='1'/>",
        "<image href='data:image/pngx;base64,AAAA' x='1'/>",
        "<image href='' x='1'/>",
    ];
    for body in outside {
        let kept = read(body).expect("still drawable");
        assert!(!kept.contains("href") && !kept.contains("host") && kept.contains("x='1'"), "{body}: {kept}");
    }
    let inside = "<use href='#a'/><image xlink:href=\"data:image/png;base64,AAAA\"/><text>href = b</text>";
    assert!(read(inside).expect("drawable").contains(inside));
    // 実体を使えば、上の見方をすり抜けられる
    assert_eq!(Picture::read(b"<!DOCTYPE svg [<!ENTITY h 'x'>]><svg width='1' height='1'>&h;</svg>"), None);
}

proptest! {
    #[test]
    fn nothing_breaks_reading(
        head in prop::sample::select(vec![&b"\xff\xd8"[..], b"\x89PNG\r\n\x1a\n", b"<svg ", b""]),
        rest in prop::collection::vec(any::<u8>(), 0..200),
        text in "(href|=| |'|\"|<svg|width|viewBox|#|日|[0-9]{1,3}|>|:){0,40}",
    ) {
        let _ = Picture::read(&[head, &rest].concat());
        let _ = Picture::read(&[head, text.as_bytes()].concat());
    }
}
