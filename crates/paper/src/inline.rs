//! 飾りとリンクのある文字。

use std::borrow::Cow;
use std::ops::Range;

use style::{Face, Style, Theme};

/// HTML の文字にする。属性の値にも使える。
pub(crate) fn escape(text: &str) -> Cow<'_, str> {
    if !text.contains(['&', '<', '>', '"', '\'', '\r', '\0']) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&#39;",
            // そのままだと、改行として読まれる
            '\r' => out += "&#13;",
            '\0' => out.push(char::REPLACEMENT_CHARACTER),
            c => out.push(c),
        }
    }
    out.into()
}

/// 同じ見た目の続く所。
#[derive(Clone, Copy, Default, PartialEq)]
struct Look {
    is_code: bool,
    /// リンクの番号。
    link: Option<usize>,
    style: Style,
}

/// 同じ見た目の続く所ごとに、囲んで書く。
pub(crate) fn write(
    out: &mut String,
    text: &str,
    spans: &[(Range<usize>, Face)],
    links: &[(Range<usize>, String)],
    theme: &Theme,
) {
    if spans.is_empty() && links.is_empty() {
        return out.push_str(&escape(text));
    }
    // 見た目が変わりうる所だけに切り、その番号で考える。1 バイトずつ持つと、大きな文書で本文の何十倍もメモリを使う
    let ends = spans.iter().map(|(at, _)| at).chain(links.iter().map(|(at, _)| at));
    // 文字の途中で切れば落ちる。作る側を信じ切らない
    let mut cuts: Vec<_> =
        ends.flat_map(|at| [at.start, at.end]).map(|at| text.floor_char_boundary(at)).collect();
    cuts.extend([0, text.len()]);
    cuts.sort_unstable();
    cuts.dedup();
    let whole = |at: &Range<usize>| {
        let index = |at: usize| cuts.partition_point(|cut| *cut < text.floor_char_boundary(at));
        let start = index(at.start);
        start..index(at.end).max(start)
    };
    let pieces = cuts.len() - 1;
    let faces = spans.iter().filter(|(_, face)| *face != Face::Code);
    let faces: Vec<_> = faces.map(|(at, face)| (whole(at), *face)).collect();
    let mut looks = vec![Look::default(); pieces];
    for (at, style) in style::segments(pieces, &faces, theme) {
        looks[at].iter_mut().for_each(|look| look.style = style);
    }
    // コードの地は CSS で決める
    for (at, _) in spans.iter().filter(|(_, face)| *face == Face::Code) {
        looks[whole(at)].iter_mut().for_each(|look| look.is_code = true);
    }
    for (n, (at, _)) in links.iter().enumerate() {
        looks[whole(at)].iter_mut().for_each(|look| look.link = Some(n));
    }
    let (mut start, mut open) = (0, None);
    for run in looks.chunk_by(|a, b| a == b) {
        let (look, end) = (run[0], start + run.len());
        let link = look.link.and_then(|n| Some((n, address(&links[n].1)?)));
        // 1 つのリンクは、途中で飾りが変わっても分けない
        if link.map(|(n, _)| n) != open {
            out.push_str(if open.is_some() { "</a>" } else { "" });
            open = link.map(|(n, _)| n);
            if let Some((_, to)) = link {
                *out += &format!("<a href=\"{}\">", escape(to));
            }
        }
        piece(out, &text[cuts[start]..cuts[end]], look);
        start = end;
    }
    out.push_str(if open.is_some() { "</a>" } else { "" });
}

fn piece(out: &mut String, text: &str, look: Look) {
    let css = css(look.style);
    let (open, close) = match (look.is_code, css.is_empty()) {
        (false, true) => (String::new(), ""),
        (false, false) => (format!("<span style=\"{css}\">"), "</span>"),
        (true, true) => ("<code>".into(), "</code>"),
        (true, false) => (format!("<code style=\"{css}\">"), "</code>"),
    };
    *out += &open;
    *out += &escape(text);
    *out += close;
}

fn css(style: Style) -> String {
    let mut css = String::new();
    if let Some(color) = style.color {
        css += &format!("color:#{:08x};", color.0);
    }
    if let Some(color) = style.background {
        css += &format!("background:#{:08x};", color.0);
    }
    css += if style.bold { "font-weight:bold;" } else { "" };
    css += if style.italic { "font-style:italic;" } else { "" };
    css += match (style.underline, style.strike) {
        (true, true) => "text-decoration:underline line-through;",
        (true, false) => "text-decoration:underline;",
        (false, true) => "text-decoration:line-through;",
        (false, false) => "",
    };
    css
}

/// 紙の外へつながってよい行き先。
///
/// ファイルを指すものは、付けない。紙を渡した相手の所には無く、相対パスは、書き出しに使った一時フォルダの名前になって残る。
fn address(to: &str) -> Option<&str> {
    let is_kind = |kind: &str| to.get(..kind.len()).is_some_and(|head| head.eq_ignore_ascii_case(kind));
    let is_open = to.starts_with('#') || ["http://", "https://", "mailto:"].iter().any(|kind| is_kind(kind));
    is_open.then_some(to)
}
