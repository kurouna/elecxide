//! 絵を画素にしたものの置き場。

use std::sync::Arc;

use editor::{Picture, PictureFormat, PictureSource};
use gpui::SvgRenderer;
use ui_gpui::draw::pictures::{make, of};
use ui_gpui::layout::rasters::{Rasters, Wanted};

fn picture() -> Arc<Picture> {
    Arc::new(Picture {
        format: PictureFormat::Svg,
        source: PictureSource::Bytes(Arc::from(&b""[..])),
        width: 1.,
        height: 1.,
    })
}

fn want(picture: &Arc<Picture>, width: u32) -> Wanted {
    Wanted { picture: picture.clone(), width, height: 1 }
}

#[test]
fn a_picture_is_made_once() {
    let (a, mut rasters) = (want(&picture(), 10), Rasters::new(0));
    let (making, _) = rasters.show(&[a.clone(), a.clone()]);
    assert_eq!((making.len(), rasters.find(&a)), (1, None));
    assert!(rasters.show(std::slice::from_ref(&a)).0.is_empty(), "作っている間は、重ねて頼まない");
    assert_eq!(rasters.made(&a, Some("a")), None);
    assert_eq!((rasters.show(std::slice::from_ref(&a)).0.len(), rasters.find(&a)), (0, Some(&"a")));
}

#[test]
fn a_broken_picture_is_not_tried_forever() {
    let (a, mut rasters) = (want(&picture(), 10), Rasters::<()>::new(0));
    let _ = rasters.show(std::slice::from_ref(&a));
    let _ = rasters.made(&a, None);
    assert!(rasters.show(std::slice::from_ref(&a)).0.is_empty());
}

/// 広さを変える間も、消えない。
#[test]
fn the_old_size_is_shown_until_the_new_one_is_ready() {
    let (p, mut rasters) = (picture(), Rasters::new(0));
    let (old, new) = (want(&p, 10), want(&p, 20));
    let _ = rasters.show(std::slice::from_ref(&old));
    let _ = rasters.made(&old, Some("old"));
    assert!(rasters.show(std::slice::from_ref(&new)).1.is_empty());
    assert_eq!(rasters.find(&new), Some(&"old"));
    let _ = rasters.made(&new, Some("new"));
    assert_eq!(rasters.find(&new), Some(&"new"));
    assert_eq!(rasters.show(std::slice::from_ref(&new)).1, ["old"], "要らなくなったものを返す");
}

#[test]
fn hidden_pictures_are_kept_within_a_limit() {
    let all: Vec<_> = (0..3).map(|_| want(&picture(), 10)).collect();
    let mut rasters = Rasters::new(20);
    for (n, a) in all.iter().enumerate() {
        let _ = rasters.show(std::slice::from_ref(a));
        let _ = rasters.made(a, Some(n));
    }
    assert!(rasters.show(&[]).1 == [0], "古いものから捨てる");
    assert_eq!(all.iter().map(|a| rasters.find(a)).collect::<Vec<_>>(), [None, Some(&1), Some(&2)]);
}

#[test]
fn an_unwanted_late_picture_is_given_back() {
    let (a, mut rasters) = (want(&picture(), 10), Rasters::new(0));
    assert_eq!(rasters.made(&a, Some("late")), Some("late"));
}

/// 8x8 の、赤 10 緑 20 青 30 の 1 色。同じコマが 2 つある。
fn gif() -> Vec<u8> {
    let head = b"GIF89a\x08\0\x08\0\x80\0\0\x0a\x14\x1e\0\0\0";
    // 毎回「消す」を挟み、1 画素を 3 ビットの 0 で書く
    let mut bits = String::new();
    (0..64).for_each(|_| bits.insert_str(0, "000100"));
    let bits = format!("101{bits}");
    let padded = format!("{bits:0>w$}", w = bits.len().next_multiple_of(8));
    let mut data: Vec<u8> = (0..padded.len() / 8)
        .map(|i| u8::from_str_radix(&padded[i * 8..i * 8 + 8], 2).expect("bits"))
        .collect();
    data.reverse();
    let frame = [&b"\x2c\0\0\0\0\x08\0\x08\0\0\x02"[..], &[data.len() as u8], &data, b"\0"].concat();
    [&head[..], &frame, &frame, b"\x3b"].concat()
}

/// 写真は、見える大きさの近くまで縮める。色と透け方は変わらない。
#[test]
fn a_large_picture_is_shrunk_on_the_way() {
    let picture = Picture::read(&gif()).map(Arc::new).expect("a picture");
    let want = of(&picture, 2., 2., 1.);
    assert_eq!((want.width, want.height), (2, 2));
    let image = make(&want, SvgRenderer::new(Arc::new(()))).expect("pixels");
    assert_eq!((image.size(0).width.0, image.size(0).height.0, image.frame_count()), (2, 2, 1));
    assert_eq!(image.as_bytes(0).expect("pixels"), [30, 20, 10, 255].repeat(4), "青、緑、赤、濃さ");
    let near = of(&picture, 5., 5., 1.);
    assert_eq!((near.width, near.height), (8, 8), "少し小さいだけなら、元のまま");
}

/// 図は頼んだ大きさちょうどに、写真は元の大きさのまま画素にする。壊れたものは作れない。
#[test]
fn pictures_become_pixels() {
    let pixels = |bytes: &[u8], width, height| {
        let picture = Arc::new(Picture::read(bytes).expect("a picture"));
        let image = make(&Wanted { picture, width, height }, SvgRenderer::new(Arc::new(())))?;
        let size = image.size(0);
        Some((size.width.0, size.height.0))
    };
    let svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><rect width="4" height="2"/></svg>"#;
    assert_eq!(pixels(svg, 30, 15), Some((30, 15)));
    let broken = [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x09\0\0\0\x09"[..], b"rest"].concat();
    assert_eq!(pixels(&broken, 9, 9), None);
}
