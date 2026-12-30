//! 文章に混じった HTML。組み方は読まず、文字と画像だけを取り出す。

/// HTML の中身の 1 つ。
#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Break,
    Image { source: String, label: String },
}

/// 中の文字を見せない要素。
const HIDDEN: [&str; 2] = ["script", "style"];
/// 前後で行の替わる要素。
const BLOCKS: [&str; 12] = ["br", "p", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "summary"];

pub fn pieces(html: &str) -> Vec<Piece> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        push_text(&mut found, &rest[..at]);
        rest = &rest[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
            continue;
        }
        // 閉じない `<` は、ただの文字
        let Some(end) = tag_end(rest) else { break };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let name = name_of(tag);
        if name.is_empty() {
            push_text(&mut found, &format!("<{tag}>"));
        } else if name == "img" {
            if let Some(source) = attribute(tag, "src") {
                found.push(Piece::Image { source, label: attribute(tag, "alt").unwrap_or_default() });
            }
        } else if BLOCKS.contains(&name.as_str()) {
            found.push(Piece::Break);
        } else if HIDDEN.contains(&name.as_str()) && !tag.starts_with('/') {
            let close = format!("</{name}");
            let after = rest.to_ascii_lowercase().find(&close);
            rest = after.map_or("", |at| &rest[at..]);
        }
    }
    push_text(&mut found, rest);
    found
}

fn push_text(found: &mut Vec<Piece>, text: &str) {
    if !text.is_empty() {
        found.push(Piece::Text(decoded(text)));
    }
}

/// タグの終わりの `>`。引用符の中のものは数えない。
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    tag.char_indices().find_map(|(at, c)| {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(at),
            _ => {}
        }
        None
    })
}

fn name_of(tag: &str) -> String {
    let name = tag.trim_start_matches('/');
    let end = name.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(name.len());
    name[..end].to_ascii_lowercase()
}

/// 属性の値。引用符が無ければ、空白までとする。
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag.split_once(char::is_whitespace)?.1.trim_start();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        // 名前の無い `=` でも、必ず先へ進む
        let (key, after) = rest.split_at(end.max(1));
        let after = after.trim_start();
        let Some(value) = after.strip_prefix('=') else {
            rest = after;
            continue;
        };
        let value = value.trim_start();
        let (value, after) = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let inner = &value[1..];
                inner.split_once(quote).unwrap_or((inner, ""))
            }
            _ => value.split_at(value.find(char::is_whitespace).unwrap_or(value.len())),
        };
        if key.eq_ignore_ascii_case(name) {
            return Some(decoded(value));
        }
        rest = after.trim_start();
    }
    None
}

/// よく使う名前だけを文字に戻す。
fn decoded(text: &str) -> String {
    const NAMES: [(&str, &str); 6] = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&nbsp;", " "),
        // 最後に戻さないと、`&amp;lt;` が `<` になる
        ("&amp;", "&"),
    ];
    NAMES.iter().fold(text.to_owned(), |text, (name, c)| text.replace(name, c))
}
