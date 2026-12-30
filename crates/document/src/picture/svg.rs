//! SVG を、描くだけで外に触らないものにし、大きさを読む。

use constants::preview::MAX_DRAWING_DEPTH;

use super::markup::{Attribute, Piece, Tag, each_piece};
use super::{depth, embedded};

/// 描くだけで外のファイルに触らない SVG。
pub(super) struct Drawing {
    pub svg: String,
    pub size: (f32, f32),
    /// 描く側が再帰する深さ。
    pub levels: usize,
}

///
/// 描く側 (usvg) が外を読みに行くのは、`<image>` と `<feImage>` の `href` だけ。そこに書かれた場所をそのまま開くので、
/// `\\host\…` なら、開いただけで相手の PC に名乗ってしまう。そこには埋め込んだ写真だけを残し、ほかの要素にも、文書の中を指す
/// `href` だけを残す。スタイルの `url(…)` と `@import`、`<!DOCTYPE … SYSTEM …>` は、描く側が読みに行かない。
pub(super) fn read(svg: &str) -> Option<Drawing> {
    let (mut kept, mut from) = (String::with_capacity(svg.len()), 0);
    let (mut root, mut deepest) = (None, 0);
    each_piece(svg, &mut |piece| {
        let Piece::Open(tag) = piece else { return };
        for Attribute { at, .. } in
            tag.attributes.iter().filter(|a| a.name == "href" && !is_inside(tag.name, a.value))
        {
            kept.push_str(&svg[from..at.start]);
            from = at.end;
        }
        deepest = deepest.max(tag.depth);
        root.get_or_insert_with(|| size(&tag));
    })?;
    kept.push_str(&svg[from..]);
    let size = root.flatten().filter(|_| deepest <= MAX_DRAWING_DEPTH)?;
    Some(Drawing { levels: depth::levels(svg)?, svg: kept, size })
}

/// 描いても、文書の外に触らない行き先か。
fn is_inside(tag: &str, href: &str) -> bool {
    match tag {
        // `#` で始まっていても、ここではファイルの名前として開かれる
        "image" | "feImage" => embedded::is_drawable(href),
        _ => href.starts_with('#'),
    }
}

/// 根の要素に書かれた大きさ。無ければ、描く範囲の大きさ。
fn size(root: &Tag<'_>) -> Option<(f32, f32)> {
    let side = |name| root.value(name)?.trim().trim_end_matches("px").parse::<f32>().ok();
    let inner = root.value("viewBox").and_then(|value| {
        let numbers = value.split(|c: char| c.is_whitespace() || c == ',').filter(|n| !n.is_empty());
        match numbers.map(str::parse).collect::<Result<Vec<f32>, _>>().ok()?[..] {
            [_, _, width, height] => Some((width, height)),
            _ => None,
        }
    });
    let size = match (side("width"), side("height"), inner) {
        _ if root.name != "svg" => return None,
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some((iw, ih))) => (w, w * ih / iw),
        (None, Some(h), Some((iw, ih))) => (h * iw / ih, h),
        (None, None, Some(inner)) => inner,
        _ => return None,
    };
    let is_side = |side: f32| side.is_finite() && side > 0.;
    (is_side(size.0) && is_side(size.1)).then_some(size)
}
