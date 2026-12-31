//! 要素ごとの見せ方。

use style::Face;

use crate::space::Space;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// 見せ方を持たない。知らない要素も、中の文字は見せる。
    Inline,
    /// 閉じるまで飾る。
    Face(Face),
    /// 囲む段落が終わっても、閉じるタグが来るまで飾る。`LASTING` の番号。
    Lasting(usize),
    Link,
    /// 前後の文字と、空白で分ける。
    Word,
    Mark,
    /// 漢字の読み。
    Reading,
    /// 上付きか下付き。字の高さは変えられないので、頭に印を置く。無いと `10<sup>9</sup>` が 109 になる。
    Script(&'static str),
    /// 前後で段落を分ける。
    Block,
    Summary,
    Paragraph,
    Heading(usize),
    Quote,
    List {
        is_ordered: bool,
    },
    Item,
    Term,
    Description,
    Code,
    Table,
    /// `thead` など。
    Section,
    Row,
    Cell {
        is_head: bool,
    },
    Caption,
    /// 中を見せない。
    Hidden,
    // 中身を持たないもの
    Break,
    Rule,
    Image,
    Input,
    Void,
    /// 1 つだけあるもの。始まりと終わりのタグは、省かれていることもある。
    Page,
}

/// 閉じ忘れると、段落をまたいで続く飾り。
pub const LASTING: [(&str, Face); 8] = [
    ("b", Face::Strong),
    ("strong", Face::Strong),
    ("i", Face::Emphasis),
    ("em", Face::Emphasis),
    ("s", Face::Strike),
    ("strike", Face::Strike),
    ("code", Face::Code),
    ("tt", Face::Code),
];

impl Role {
    /// `space` は、要素の中 (`Space::of_child`)。図か数式の要素は、名前が同じでも HTML の見せ方をしない。
    pub fn of(name: &str, space: Space) -> Self {
        match (space, Self::of_html(name)) {
            (Space::Html, role) => role,
            (Space::Drawing, _) | (_, Self::Hidden) => Self::Hidden,
            _ => Self::Inline,
        }
    }

    fn of_html(name: &str) -> Self {
        if let Some(lasting) = LASTING.iter().position(|(n, _)| *n == name) {
            return Self::Lasting(lasting);
        }
        match name {
            "kbd" | "samp" => Self::Face(Face::Code),
            "var" | "cite" | "dfn" => Self::Face(Face::Emphasis),
            "del" => Self::Face(Face::Strike),
            "a" => Self::Link,
            "button" | "select" | "optgroup" | "option" => Self::Word,
            "q" => Self::Mark,
            "rt" => Self::Reading,
            "sup" => Self::Script("^"),
            "sub" => Self::Script("_"),
            "p" => Self::Paragraph,
            "h1" => Self::Heading(1),
            "h2" => Self::Heading(2),
            "h3" => Self::Heading(3),
            "h4" => Self::Heading(4),
            "h5" => Self::Heading(5),
            "h6" => Self::Heading(6),
            "blockquote" => Self::Quote,
            "ul" | "menu" | "dir" | "dl" => Self::List { is_ordered: false },
            "ol" => Self::List { is_ordered: true },
            "li" => Self::Item,
            "dt" => Self::Term,
            "dd" => Self::Description,
            "pre" | "listing" | "xmp" => Self::Code,
            "table" => Self::Table,
            "thead" | "tbody" | "tfoot" => Self::Section,
            "tr" => Self::Row,
            "td" => Self::Cell { is_head: false },
            "th" => Self::Cell { is_head: true },
            "caption" => Self::Caption,
            "summary" => Self::Summary,
            "address" | "article" | "aside" | "center" | "details" | "dialog" | "div" | "fieldset"
            | "figcaption" | "figure" | "footer" | "form" | "header" | "hgroup" | "legend" | "main"
            | "nav" | "search" | "section" => Self::Block,
            // `rp` の代わりの括弧は、どの読みにも付ける
            "script" | "style" | "template" | "noscript" | "title" | "datalist" | "iframe" | "noembed"
            | "noframes" | "rp" | "annotation" | "annotation-xml" => Self::Hidden,
            "br" => Self::Break,
            "hr" => Self::Rule,
            "img" | "image" => Self::Image,
            "input" => Self::Input,
            "area" | "base" | "basefont" | "bgsound" | "col" | "embed" | "frame" | "keygen" | "link"
            | "meta" | "param" | "source" | "track" | "wbr" => Self::Void,
            "html" | "head" | "body" => Self::Page,
            _ => Self::Inline,
        }
    }

    /// 中身も終わりのタグも無い。
    pub fn is_void(self) -> bool {
        matches!(self, Self::Break | Self::Rule | Self::Image | Self::Input | Self::Void | Self::Page)
    }

    /// 前後で段落が替わる。
    pub fn is_block(self) -> bool {
        !matches!(
            self,
            Self::Inline
                | Self::Face(_)
                | Self::Lasting(_)
                | Self::Link
                | Self::Word
                | Self::Mark
                | Self::Reading
                | Self::Script(_)
                | Self::Hidden
                | Self::Break
                | Self::Image
                | Self::Input
                | Self::Void
                | Self::Page
        )
    }

    /// 始まると、開いている段落を閉じる。
    pub fn ends_paragraph(self) -> bool {
        // 表の部品は、置き場所のほうが決まっている
        self.is_block() && !self.is_table_part()
    }

    /// 表の中でだけ意味を持つ。
    pub fn is_table_part(self) -> bool {
        matches!(self, Self::Section | Self::Row | Self::Cell { .. } | Self::Caption)
    }

    /// 同じ終わり方をするものを、1 つの名前で呼ぶ。
    pub fn key<'a>(self, name: std::borrow::Cow<'a, str>) -> std::borrow::Cow<'a, str> {
        match self {
            Self::Heading(_) => HEADING.into(),
            Self::Section => SECTION.into(),
            Self::Cell { .. } => CELL.into(),
            _ => name,
        }
    }
}

pub const HEADING: &str = "h1";
pub const SECTION: &str = "tbody";
pub const CELL: &str = "td";
