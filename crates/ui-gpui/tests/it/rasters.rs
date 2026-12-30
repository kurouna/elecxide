//! 絵を画素にしたものの置き場。

use std::sync::Arc;

use constants::preview::{MAX_DRAWING_ELEMENTS, MAX_DRAWING_LEVELS, MAX_PICTURE_BYTES};
use editor::{Picture, PictureFormat, PictureSource};
use gpui::SvgRenderer;
use proptest::prelude::*;
use ui_gpui::draw::pictures::{make, of};
use ui_gpui::layout::rasters::{Rasters, Wanted};

fn picture() -> Arc<Picture> {
    Arc::new(Picture {
        format: PictureFormat::Svg { levels: 1 },
        source: PictureSource::Bytes(Arc::from(&b""[..])),
        width: 1.,
        height: 1.,
    })
}

fn want(picture: &Arc<Picture>, width: u32) -> Wanted {
    Wanted { picture: picture.clone(), width, height: 1 }
}

fn shown<T>(rasters: &mut Rasters<T>, wanted: &[&Wanted]) -> usize {
    rasters.show(&wanted.iter().copied().cloned().collect::<Vec<_>>()).len()
}

#[test]
fn a_picture_is_made_once() {
    let p = picture();
    let (a, mut rasters) = (want(&p, 10), Rasters::new(0));
    assert_eq!((shown(&mut rasters, &[&a, &a]), rasters.find(&a)), (1, None));
    assert_eq!(shown(&mut rasters, &[&a]), 0, "作っている間は、重ねて頼まない");
    rasters.made(a.clone(), Some("a"));
    assert_eq!((shown(&mut rasters, &[&a]), rasters.find(&a)), (0, Some(&"a")));
}

/// 大きさを変えても、もう 1 度は試さない。
#[test]
fn a_broken_picture_is_not_tried_forever() {
    let p = picture();
    let (a, mut rasters) = (want(&p, 10), Rasters::<()>::new(0));
    assert_eq!(shown(&mut rasters, &[&a]), 1);
    rasters.made(a.clone(), None);
    assert!(rasters.sweep(&[]).is_empty());
    assert_eq!(shown(&mut rasters, &[&a, &want(&p, 11)]), 0);
}

/// 広さを変える間も、消えない。
#[test]
fn the_old_size_is_shown_until_the_new_one_is_ready() {
    let (p, mut rasters) = (picture(), Rasters::new(100));
    let (old, new) = (want(&p, 10), want(&p, 20));
    shown(&mut rasters, &[&old]);
    rasters.made(old, Some("old"));
    shown(&mut rasters, &[&new]);
    assert!(rasters.sweep(std::slice::from_ref(&new)).is_empty());
    assert_eq!(rasters.find(&new), Some(&"old"));
    rasters.made(new.clone(), Some("new"));
    assert_eq!(rasters.find(&new), Some(&"new"));
    assert_eq!(rasters.sweep(&[new]), ["old"], "見えている絵の、ほかの大きさは要らない");
}

/// 広さを変え続けても、仕事も絵も溜まらない。
#[test]
fn one_size_is_made_at_a_time() {
    let (p, mut rasters) = (picture(), Rasters::new(1000));
    let (mut running, mut started, mut left) = (None, 0, 0);
    for width in 1..=100 {
        let wanted = [want(&p, width)];
        let making = rasters.show(&wanted);
        assert!(making.len() <= 1 && (running.is_none() || making.is_empty()));
        started += making.len();
        left += making.len();
        running = making.into_iter().next().or(running);
        left -= rasters.sweep(&wanted).len();
        assert!(left <= 2, "見せているものと、作っているもの");
        // 1 つ作る間に、10 回広がる
        if width % 10 == 0
            && let Some(done) = running.take()
        {
            let made = done.width;
            rasters.made(done, Some(made));
        }
    }
    assert_eq!(started, 10);
    let last = want(&p, 100);
    let making = rasters.show(std::slice::from_ref(&last)).remove(0);
    rasters.made(making, Some(100));
    assert_eq!(rasters.find(&last), Some(&100), "最後は、見えている大きさになる");
}

/// 2 つのペインに、違う大きさで見えていても、どちらも作る。
#[test]
fn two_sizes_can_be_seen_at_once() {
    let (p, mut rasters) = (picture(), Rasters::new(0));
    let both = [want(&p, 10), want(&p, 20)];
    for _ in 0..2 {
        let making = rasters.show(&both).remove(0);
        let width = making.width;
        rasters.made(making, Some(width));
        assert!(rasters.sweep(&both).is_empty());
    }
    assert_eq!(both.each_ref().map(|want| rasters.find(want)), [Some(&10), Some(&20)]);
    assert!(rasters.show(&both).is_empty());
}

#[test]
fn hidden_pictures_are_kept_within_a_limit() {
    let pictures: Vec<_> = (0..4).map(|_| picture()).collect();
    let all: Vec<_> = pictures.iter().map(|p| want(p, 10)).collect();
    let mut rasters = Rasters::new(20);
    for (n, a) in all.iter().enumerate() {
        shown(&mut rasters, &[a]);
        // 最後のものは壊れている。画素が無いので、枠を使わない
        rasters.made(a.clone(), (n < 3).then_some(n));
    }
    assert_eq!(rasters.sweep(&[]), [0], "古いものから捨てる");
    assert_eq!(all.iter().map(|a| rasters.find(a)).collect::<Vec<_>>(), [None, Some(&1), Some(&2), None]);
}

/// プレビューを閉じたら、取っておく枠が空いていても捨てる。
#[test]
fn pictures_of_closed_documents_are_dropped() {
    let (open, closed, late) = (picture(), picture(), picture());
    let mut rasters = Rasters::new(1000);
    for (p, name) in [(&open, "open"), (&closed, "closed")] {
        shown(&mut rasters, &[&want(p, 10)]);
        rasters.made(want(p, 10), Some(name));
    }
    let making = want(&late, 10);
    shown(&mut rasters, &[&making]);
    assert!(rasters.sweep(&[]).is_empty(), "まだどれも開いている");
    drop((closed, late));
    assert_eq!(rasters.sweep(&[]), ["closed"]);
    // 作っている間に閉じたもの
    rasters.made(making, Some("late"));
    assert_eq!(rasters.sweep(&[]), ["late"]);
    assert_eq!(rasters.find(&want(&open, 10)), Some(&"open"));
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

/// 画面の倍率が 1 でなければ、見える大きさより多くの画素が要る。
#[test]
fn pixels_follow_the_scale_of_the_screen() {
    let sides = |format, scale| {
        let source = PictureSource::Bytes(Arc::from(&b""[..]));
        let want = of(&Arc::new(Picture { format, source, width: 400., height: 200. }), 50., 25., scale);
        (want.width, want.height)
    };
    let svg = [1., 1.25, 1.5, 2.].map(|scale| sides(PictureFormat::Svg { levels: 1 }, scale));
    assert_eq!(svg, [(50, 25), (63, 31), (75, 38), (100, 50)]);
    let photo = [1., 1.25, 2., 2.5].map(|scale| sides(PictureFormat::Png, scale));
    assert_eq!(photo, [(50, 25), (100, 50), (100, 50), (200, 100)], "見える大きさを下回らない");
}

/// 何枚もの画面に広げた窓では、描く道具が受け取れる幅を超える。
#[test]
fn a_very_wide_drawing_is_still_drawn() {
    let svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="20000" height="1"><rect width="9" height="1"/></svg>"#;
    let picture = Arc::new(Picture::read(svg).expect("a picture"));
    let want = of(&picture, 11520., 0.576, 1.);
    let image = make(&want, SvgRenderer::new(Arc::new(()))).expect("pixels");
    assert_eq!((image.size(0).width.0 as u32, image.size(0).height.0 as u32), (want.width, want.height));
}

/// 参照の連なりと入れ子を、描く側は再帰でたどる。裏のスレッドのスタックは小さく、溢れると編集器ごと落ちる。
#[test]
fn a_deep_drawing_does_not_overflow() {
    let links = |count: usize, one: &dyn Fn(usize) -> String, first: &str| {
        let chain: String = (0..count).map(one).collect();
        format!("<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>{chain}{first}</svg>")
    };
    const NESTED: usize = 240;
    let drawings = [
        links(500, &|n| format!("<use id='a{n}' href='#a{}'/>", n + 1), "<path id='a500' d='M0 0h8v8'/>"),
        links(
            3000,
            &|n| format!("<mask id='a{n}'><path d='M0 0h8v8' mask='url(#a{})'/></mask>", n + 1),
            "<path d='M0 0h8v8' mask='url(#a0)'/>",
        ),
        links(
            3000,
            &|n| format!("<clipPath id='a{n}' clip-path='url(#a{})'><path d='M0 0h8v8'/></clipPath>", n + 1),
            "<path d='M0 0h8v8' clip-path='url(#a0)'/>",
        ),
        links(
            3000,
            &|n| {
                format!(
                    "<pattern id='a{n}' width='1' height='1'><path d='M0 0h8v8' fill='url(#a{})'/></pattern>",
                    n + 1
                )
            },
            "<path d='M0 0h8v8' fill='url(#a0)'/>",
        ),
        links(
            100,
            &|n| {
                let (open, close) = ("<g>".repeat(NESTED), "</g>".repeat(NESTED));
                format!("<mask id='a{n}'>{open}<path d='M0 0h8v8' mask='url(#a{})'/>{close}</mask>", n + 1)
            },
            "<path d='M0 0h8v8' mask='url(#a0)'/>",
        ),
        links(
            100,
            &|n| {
                let (open, close) = ("<g opacity='.9'>".repeat(NESTED), "</g>".repeat(NESTED));
                format!("<mask id='a{n}'>{open}<path d='M0 0h8v8' mask='url(#a{})'/>{close}</mask>", n + 1)
            },
            "<path d='M0 0h8v8' mask='url(#a0)'/>",
        ),
    ];
    for svg in drawings {
        let picture = Arc::new(Picture::read(svg.as_bytes()).expect("a picture"));
        let image = make(&Wanted { picture, width: 8, height: 8 }, SvgRenderer::new(Arc::new(())));
        assert!(image.is_some(), "{} bytes", svg.len());
    }
}

fn whole(inside: &str) -> String {
    let spaces = "xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'";
    format!("<svg {spaces} width='8' height='8'>{inside}</svg>")
}

/// 断られたものは `None`。
fn is_drawn(svg: &str) -> Option<bool> {
    let picture = Arc::new(Picture::read(svg.as_bytes())?);
    Some(make(&Wanted { picture, width: 8, height: 8 }, SvgRenderer::new(Arc::new(()))).is_some())
}

/// 断られない、いちばん深い所。1 段が重い要素を重ねる。
#[test]
fn the_deepest_drawing_does_not_overflow() {
    const NESTED: usize = 240;
    let chain = |open: &str, close: &str, count: usize| {
        let (open, close) = (open.repeat(NESTED), close.repeat(NESTED));
        let one = |n: usize| {
            let paint = format!("fill='url(#a{})'", n + 1);
            format!(
                "<pattern id='a{n}' width='1' height='1'>{open}<path d='M0 0h8v8' {paint}/>{close}</pattern>"
            )
        };
        let patterns: String = (0..count).map(one).collect();
        is_drawn(&whole(&format!("{patterns}<path d='M0 0h8v8' fill='url(#a0)'/>")))
    };
    let most = MAX_DRAWING_LEVELS / (NESTED + 2);
    for (open, close) in [("<svg>", "</svg>"), ("<g opacity='.9'>", "</g>"), ("<switch>", "</switch>")] {
        assert_eq!(chain(open, close, most - 1), Some(true), "{open}");
        assert_eq!(chain(open, close, most + 1), None, "{open}");
    }
}

/// `<use>` が写したものは、`<use>` の塗りを受け継ぐ。写した先の深さの分も、描く側は再帰する。
#[test]
fn a_deep_copy_does_not_overflow() {
    const NESTED: usize = 100;
    let shape = format!("{}<path d='M0 0h8v8'/>{}", "<g>".repeat(NESTED), "</g>".repeat(NESTED));
    let chain = |count: usize| {
        let one = |n: usize| {
            let paint = format!("<use href='#x' fill='url(#a{})'/>", n + 1);
            format!("<pattern id='a{n}' width='1' height='1'>{paint}</pattern>")
        };
        let patterns: String = (0..count).map(one).collect();
        is_drawn(&whole(&format!("<g id='x'>{shape}</g>{patterns}<use href='#x' fill='url(#a0)'/>")))
    };
    let most = MAX_DRAWING_LEVELS / (NESTED + 1);
    assert_eq!((chain(most / 2), chain(most * 2)), (Some(true), None));
}

/// 大きいだけで浅い図は、上限の近くまで描ける。
#[test]
fn a_large_flat_drawing_is_drawn() {
    let step = "l1 1l-1 -1";
    let steps = step.repeat((MAX_PICTURE_BYTES - 1000) / step.len());
    assert_eq!(is_drawn(&whole(&format!("<path d='M0 0{steps}'/>"))), Some(true));
    let shapes = "<g><path d='M0 0h8v8'/></g>".repeat(MAX_DRAWING_ELEMENTS / 10);
    assert_eq!(is_drawn(&whole(&shapes)), Some(true));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// 断られなかったものは、参照がどうつながっていても描き終わる。見落とすと、試験ごと落ちるか、終わらない。
    #[test]
    fn what_is_read_is_drawn_to_the_end(
        parts in prop::collection::vec(
            (0usize..8, prop::collection::vec((0usize..6, 0usize..18, 0usize..12), 0..3), 0usize..18, 0usize..12),
            1..7,
        ),
        rules in prop::collection::vec((0usize..6, 0usize..14, 0usize..12), 0..3),
    ) {
        let refers = |way: usize, to: usize| match way {
            0 => format!("fill='url(#a{to})'"),
            1 => format!("stroke='url(#a{to})'"),
            2 => format!("mask='url(#a{to})'"),
            3 => format!("clip-path='url( \"#a{to}\" )'"),
            4 => format!("marker-end='url(#a{to})'"),
            5 => format!("style='marker:url(#a{to})'"),
            6 => format!("filter='url(#a{to})'"),
            7 => format!("href='#a{to}'"),
            8 => format!("style='fill:/*;*/url(#a{to})'"),
            9 => "mask='inherit' clip-path='inherit'".to_owned(),
            10 => format!("class='c{to}'"),
            11 => format!("style='mask:url(#a{to});stroke:url(#a{to})'"),
            // 描く側は、名前空間の違う属性も同じ名前として探す
            12 => format!("xml:class='c{to}' class='x'"),
            13 => format!("style='fill:/*;mask:url(#x)*/url(#a{to})'"),
            14 => "fill='context-fill' stroke='context-stroke'".to_owned(),
            15 => format!("marker-mid='url(#a{to})'"),
            _ => String::new(),
        };
        let css = |&(on, way, to): &(usize, usize, usize)| {
            let on = ["path", ".c1", "g > path", "*", "#a1", "mask,pattern"][on];
            let name = ["fill", "stroke", "mask", "clip-path", "marker", "marker-end", "filter"][way % 7];
            format!("{on}{{{name}:url(#a{to})}}")
        };
        let shape = |&(kind, way, to): &(usize, usize, usize)| {
            let refers = refers(way, to);
            match kind {
                0 => format!("<path d='M0 0h8v8' {refers}/>"),
                1 => format!("<use {refers} href='#a{to}'/>").replacen("href", "x", usize::from(way == 7)),
                2 => format!("<g {refers}><path d='M0 0h8v8'/><path d='M0 0h4v4'/></g>"),
                3 => format!("<text {refers}>x<tspan>y</tspan></text>"),
                4 => format!("<use {refers} xlink:href='#a{to}'/><path d='M0 0h1v1h1v1h1v1z' {refers}/>"),
                _ => format!("<g {refers}><g><use href='#a{to}'/></g></g>"),
            }
        };
        let mut body = format!("<style>{}</style>", rules.iter().map(css).collect::<String>());
        let mut ends = String::new();
        for (i, (kind, shapes, way, to)) in parts.iter().enumerate() {
            let kind = ["g", "mask", "clipPath", "pattern", "marker", "symbol", "linearGradient", "g"][*kind];
            let inside: String = shapes.iter().map(shape).collect();
            let refers = refers(*way, *to);
            let id = if way % 3 == 0 { "xml:id" } else { "id" };
            body += &format!("<{kind} {id}='a{i}' width='4' height='4' markerWidth='4' markerHeight='4' {refers}>{inside}");
            // ときどき、次のものを中に入れる
            let is_open = to % 2 == 0;
            let end = format!("</{kind}>");
            if is_open { ends.insert_str(0, &end) } else { body += &end }
        }
        let svg = whole(&format!("<g stroke='red'>{body}{ends}{}</g>", shape(&(0, 0, 0))));
        prop_assert!(is_drawn(&svg) != Some(false), "{}", svg);
    }
}
