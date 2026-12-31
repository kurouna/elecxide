//! 絵の大きさと、外を指すもの。

use document::{Picture, PictureFormat, PictureSource, first_frame};
use proptest::prelude::*;

fn bytes(picture: &Picture) -> &[u8] {
    let PictureSource::Bytes(bytes) = &picture.source else { panic!("{picture:?}") };
    bytes
}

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
    assert_eq!(size(&jpeg(b"")), Some((PictureFormat::Jpeg, 772., 258.)));
    assert_eq!(size(b"GIF89a\x05\x01\x03\0\x80\0\0"), Some((PictureFormat::Gif, 261., 3.)));
    let webp = |rest: &[u8]| [b"RIFF\0\0\0\0WEBP", rest].concat();
    let is_webp = |rest: &[u8]| size(&webp(rest)).map(|(format, w, h)| (format == PictureFormat::Webp, w, h));
    assert_eq!(is_webp(b"VP8 \0\0\0\0abc\x9d\x01\x2a\x05\x41\x03\0"), Some((true, 261., 3.)));
    assert_eq!(is_webp(b"VP8L\0\0\0\0\x2f\x04\xc1\0\0"), Some((true, 261., 4.)));
    assert_eq!(is_webp(b"VP8X\0\0\0\0\x10\0\0\0\x04\x01\0\x02\0\0"), Some((true, 261., 3.)));
    assert_eq!(
        is_webp(b"VP8X\0\0\0\0\x12\0\0\0\x04\x01\0\x02\0\0"),
        None,
        "動くものは、すべてのコマを開くことになる"
    );
    for bytes in [
        &png(0, 5)[..],
        &png(60_000, 60_000),
        &png(20_000, 1),
        &png(1, 1)[..20],
        b"\xff\xd8",
        b"",
        b"GIF89a",
        b"text",
    ] {
        assert_eq!(size(bytes), None, "{bytes:?}");
    }
}

/// 大きさは 772x258。`more` は、頭に置く区切り。
fn jpeg(more: &[u8]) -> Vec<u8> {
    let rest = b"\xff\xe0\0\x04ab\xff\xc4\0\x03x\xff\xff\xc2\0\x0b\x08\x01\x02\x03\x04rest";
    [b"\xff\xd8", more, rest].concat()
}

/// 長さを持たない区切りを飛ばし、画素が始まったら諦める。
#[test]
fn marks_without_a_length_are_stepped_over() {
    let size = |more: &[u8]| Picture::read(&jpeg(more)).map(|p| (p.width, p.height));
    for more in [&b"\xff\x01"[..], b"\xff\xd0\xff\xd7", b"\xff\xff\xff\x01", b"\xff\xd8"] {
        assert_eq!(size(more), Some((772., 258.)), "{more:x?}");
    }
    // 画素か終わりの後ろにあるものは、大きさではない
    for more in [&b"\xff\xda\0\x02"[..], b"\xff\xd9", b"\xff\0"] {
        assert_eq!(size(more), None, "{more:x?}");
    }
}

/// 横にして撮った写真は、起こした後の大きさになる。
#[test]
fn a_turned_photo_is_measured_upright() {
    let turned = |order: &[u8], tag: [&[u8]; 4]| {
        let body = [&b"Exif\0\0"[..], order, &tag.concat()].concat();
        let len = (body.len() as u16 + 2).to_be_bytes();
        let bytes = jpeg(&[&b"\xff\xe1"[..], &len, &body].concat());
        Picture::read(&bytes).map(|p| (p.width, p.height))
    };
    let little = |way: u8| {
        turned(b"II\x2a\0\x08\0\0\0", [b"\x01\0", b"\x12\x01\x03\0\x01\0\0\0", &[way, 0, 0, 0], b"\0\0\0\0"])
    };
    let big = |way: u8| {
        turned(b"MM\0\x2a\0\0\0\x08", [b"\0\x01", b"\x01\x12\0\x03\0\0\0\x01", &[0, way, 0, 0], b"\0\0\0\0"])
    };
    for (way, size) in [
        (1, (772., 258.)),
        (3, (772., 258.)),
        (5, (258., 772.)),
        (6, (258., 772.)),
        (8, (258., 772.)),
        (9, (772., 258.)),
    ] {
        assert_eq!((little(way), big(way)), (Some(size), Some(size)), "{way}");
    }
}

/// 動く GIF は、最初のコマだけを開く。
#[test]
fn an_animation_is_cut_to_its_first_frame() {
    let head = b"GIF89a\x01\0\x01\0\x80\0\0abcdef";
    let control = b"\x21\xf9\x04\0\0\0\0\0";
    let frame = b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0";
    let whole = [&head[..], control, frame, control, frame, b"\x3b"].concat();
    let first = [&head[..], control, frame, b"\x3b"].concat();
    assert_eq!(first_frame(&whole).as_ref(), Some(&first));
    assert_eq!(first_frame(&first).as_ref(), Some(&first));
    for cut in 0..first.len() - 1 {
        assert_eq!(first_frame(&whole[..cut]), None, "{cut}");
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
    assert_eq!(size("viewBox='0\t0\n300\r\n200'/>"), Some((300., 200.)));
    for rest in [
        "/>",
        "width='0' height='5'/>",
        "width='NaN' height='5'/>",
        "width='1e39' height='5'/>",
        "viewBox='0 0 0 0' width='1'/>",
        "viewBox='0 x 0 5 5'/>",
        "",
    ] {
        assert_eq!(size(rest), None, "{rest}");
    }
    let whole = |text: &str| Picture::read(text.as_bytes()).map(|p| p.width);
    let root = "<svg width='30' height='20'/>";
    for before in [
        "<!-- <svg width='9' height='9'/> -->",
        "<?x <svg width='9' height='9'/> ?>",
        "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"<svg width='9' height='9'/>\">",
        "<!DOCTYPE svg [<!-- <svg width='9' height='9'/> --><!ATTLIST svg a CDATA #IMPLIED> ]>",
        "\u{feff}",
    ] {
        assert_eq!(whole(&format!("{before}{root}")), Some(30.), "{before}");
    }
    assert_eq!(whole("<s:svg xmlns:s='http://www.w3.org/2000/svg' width='7' height='7'/>"), Some(7.));
    assert_eq!(whole("<html><svg width='7' height='7'/></html>"), None, "根でないもの");
}

/// 描く側は、書かれた場所をそのまま読みに行く。
#[test]
fn a_picture_never_reaches_outside() {
    let read = |body: &str| {
        let picture = svg(&format!("width='1' height='1'>{body}</svg>"))?;
        Some(String::from_utf8(bytes(&picture).to_vec()).expect("utf-8"))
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
        r"<image href='&#x5c;&#x5c;host\a.png' x='1'/>",
        "<image href='#host' x='1'/>",
        // `,` が無ければ、埋め込んだものとは読まれず、ファイルの名前になる
        "<image href='data:image/png;/../../host' x='1'/>",
        "<image href='data:image/png;host#;base64,AAAA' x='1'/>",
    ];
    for body in outside {
        let kept = read(body).expect("still drawable");
        assert!(!kept.contains("href") && !kept.contains("host") && kept.contains("x='1'"), "{body}: {kept}");
    }
    // `href='x'` だけを除くと、前後がつながって、外を指す属性になる
    assert_eq!(read(r"<image href href='x'='\\host\share\a.png' x='1'/>"), None);
    // 前の属性の値に、文書の中を指す `href` が見える
    let hidden = read(r##"<image a='href="#' href='//host/a' b='"' x='1'/>"##).expect("drawable");
    assert!(hidden.contains(r##"a='href="#' "##) && !hidden.contains("host"), "{hidden}");
    let inside = format!(
        "<use href='#a'/><image xlink:href=\"{}\"/><text a='href=\"x\"'>href = b</text>\
         <!-- <image href='//b'/> --><![CDATA[<image href='//b'/>]]>",
        embedded(&png(3, 3))
    );
    assert!(read(&inside).expect("drawable").contains(&inside));
    // 実体を使えば、上の見方をすり抜けられる
    assert_eq!(Picture::read(b"<!DOCTYPE svg [<!ENTITY h 'x'>]><svg width='1' height='1'>&h;</svg>"), None);
}

fn embedded(bytes: &[u8]) -> String {
    Picture::embed("image/png", bytes)
}

/// 描く側は、小さく見せる写真も元の大きさで開く。
#[test]
fn a_photo_inside_a_drawing_has_the_same_limits() {
    let kept = |url: &str| {
        let picture = svg(&format!("width='1' height='1'><image href='{url}'/></svg>")).expect("drawable");
        String::from_utf8_lossy(bytes(&picture)).contains("href")
    };
    let small = embedded(&png(3000, 3000));
    assert!(kept(&small));
    assert!(!kept(&embedded(&png(60_000, 60_000))) && !kept(&embedded(&png(20_000, 1))));
    let (start, end) = small.split_at(40);
    for turn in ["\n   ", "&#10;", "&#xA;"] {
        assert!(kept(&format!("{start}{turn}{end}")), "折り返して書いたもの: {turn:?}");
    }
    assert!(!kept(&format!("{start}&#65;{end}")));
    assert!(kept(&small.replace("data:image/png;base64", "DATA:Image/PNG;Base64")));
    // 頭だけを確かめる。後ろがどれだけ長くてもよい
    let long = format!("{}{}", small.trim_end_matches('='), ("A".repeat(75) + "&#10;").repeat(40_000));
    assert!(kept(&long));
}

/// 描く側は再帰でたどるので、深いものは編集器ごと落とす。
#[test]
fn a_deep_drawing_is_refused() {
    let nested =
        |n: usize| svg(&format!("width='1' height='1'>{}{}</svg>", "<g>".repeat(n), "</g>".repeat(n)));
    assert!(nested(100).is_some());
    assert!(nested(1000).is_none() && nested(200_000).is_none());
    let beside = "<g></g><g/>".repeat(1000);
    assert!(svg(&format!("width='1' height='1'>{beside}</svg>")).is_some());
}

proptest! {
    /// どう書いても、除いた後に、外を指す `href` は残らない。
    #[test]
    fn what_is_kept_is_already_clean(
        body in "(<image|<g|/>|>|</g>| |\n|=|'|\"|href|xlink:|x|'#a'|'//host'|=\"//host\"|<!--|-->|<!\\[CDATA\\[|\\]\\]>|&#92;){0,30}",
    ) {
        if let Some(picture) = svg(&format!("width='1' height='1'>{body}</svg>")) {
            let once = bytes(&picture).to_vec();
            let twice = Picture::read(&once).expect("readable");
            prop_assert_eq!(&once[..], bytes(&twice));
        }
    }

    #[test]
    fn nothing_breaks_reading(
        head in prop::sample::select(vec![&b"\xff\xd8"[..], b"\x89PNG\r\n\x1a\n", b"<svg ", b""]),
        rest in prop::collection::vec(any::<u8>(), 0..200),
        text in "(href|=| |'|\"|<svg|width|viewBox|#|日|[0-9]{1,3}|>|:|<!DOCTYPE|\\[|\\]|<!--|-->|<\\?|/>|</){0,40}",
    ) {
        let _ = Picture::read(&[head, &rest].concat());
        let _ = Picture::read(&[head, text.as_bytes()].concat());
    }
}

/// 書き込んだものは、そのまま読める。長さが 3 で割り切れなくても。
#[test]
fn what_is_embedded_can_be_read_back() {
    for more in ["", " ", "  "] {
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"3\" height=\"4\"></svg>{more}");
        let url = Picture::embed("image/svg+xml", svg.as_bytes());
        let picture = Picture::embedded(&url).expect("picture");
        assert_eq!((picture.width, picture.height), (3., 4.));
        assert_eq!(picture.source, PictureSource::Bytes(svg.as_bytes().into()));
    }
}
