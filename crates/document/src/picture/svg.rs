//! SVG を、描くだけで外に触らないものにし、大きさを読む。

use std::borrow::Cow;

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
pub(super) fn without_outside(svg: &str) -> Option<Cow<'_, str>> {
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
pub(super) fn size(svg: &str) -> Option<(f32, f32)> {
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
