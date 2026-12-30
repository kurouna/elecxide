//! 図 (svg) と数式 (math)。中では、同じ名前でも HTML の要素ではない。

use crate::token::Tag;

/// 要素の中が、何として読まれるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Html,
    Drawing,
    Formula,
    /// 図か数式の要素だが、中に書いたものは HTML になる (`foreignObject` など)。
    Joint,
}

impl Space {
    /// ここで始まる要素の中。
    pub fn of_child(self, tag: &Tag<'_>) -> Self {
        match (self, &*tag.name) {
            (_, "svg") => Self::Drawing,
            (_, "math") => Self::Formula,
            (Self::Drawing, "foreignobject" | "desc" | "title")
            | (Self::Formula, "mi" | "mo" | "mn" | "ms" | "mtext") => Self::Joint,
            (Self::Formula, "annotation-xml") if has_html(tag) => Self::Joint,
            (Self::Drawing | Self::Formula, _) => self,
            (Self::Html | Self::Joint, _) => Self::Html,
        }
    }

    /// ここに書いた要素は、HTML のもの。
    pub fn holds_html(self) -> bool {
        matches!(self, Self::Html | Self::Joint)
    }
}

fn has_html(tag: &Tag<'_>) -> bool {
    let encoding = tag.get("encoding").unwrap_or_default().to_ascii_lowercase();
    matches!(&*encoding, "text/html" | "application/xhtml+xml")
}

/// 図の中には書けない要素。閉じ忘れた図は、これが来たら終わる。
pub fn ends_drawing(tag: &Tag<'_>) -> bool {
    match &*tag.name {
        "b" | "big" | "blockquote" | "body" | "br" | "center" | "code" | "dd" | "div" | "dl" | "dt"
        | "em" | "embed" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "head" | "hr" | "i" | "img" | "li"
        | "listing" | "menu" | "meta" | "nobr" | "ol" | "p" | "pre" | "ruby" | "s" | "small" | "span"
        | "strong" | "strike" | "sub" | "sup" | "table" | "tt" | "u" | "ul" | "var" => true,
        // 図にも `font` がある
        "font" => ["color", "face", "size"].iter().any(|name| tag.has(name)),
        _ => false,
    }
}
