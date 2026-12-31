//! 文書を、紙に出すための 1 枚の HTML にする。
//!
//! PDF にするのも、印刷の画面を出すのも、これを読むブラウザの仕事。外のものは何も指さず、画像も中に書き込むので、
//! ブラウザがファイルやネットワークを読みに行くことは無い。

mod body;
mod inline;

use constants::paper::{FONT, FONT_SIZE, HEADER_MARGIN, THEME};
use document::{Document, Ink, Picture};
use style::{Part, Theme};

use body::Writer;
use inline::escape;

/// 紙に出すもの。
pub struct Page<'a> {
    pub title: &'a str,
    pub body: Body<'a>,
    /// タブの幅 (桁)。
    pub tab_width: usize,
    pub usage: Usage<'a>,
}

pub enum Body<'a> {
    /// 飾りの無い文字。書かれたとおりに出す。
    Plain(&'a str),
    Document(&'a Document),
}

/// 何に使うページか。
pub enum Usage<'a> {
    /// そのまま PDF にする。紙はこちらで決める。
    Pdf(&'a Layout),
    /// 開いたら、印刷の画面を出す。紙は、その画面で選ぶ。
    Print {
        /// 誰にも当てられない、英数字の合い言葉。これを持つスクリプトだけが動く。
        secret: &'a str,
    },
}

/// 紙と余白。長さは mm。
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub margin: f32,
    /// 上に題、下にページの番号を入れる。
    pub has_header: bool,
}

/// 絵の中身を読む道具。読めないなら `None`。
pub type Load<'a> = &'a dyn Fn(&Picture) -> Option<Vec<u8>>;

/// 紙の上の図の見た目。画面の配色は持ち込まない。暗い配色のままでは、紙が真っ黒になる。
pub fn ink() -> Ink {
    let theme = Theme::named(THEME);
    Ink {
        background: theme.color(Part::Background),
        foreground: theme.color(Part::Foreground),
        is_dark: false,
        font: FONT.into(),
        size: FONT_SIZE,
    }
}

pub fn html(page: &Page<'_>, load: Load<'_>) -> String {
    let title = escape(page.title);
    let (rule, script, allowed) = match page.usage {
        Usage::Pdf(layout) => (page_rule(layout, page.title), String::new(), String::new()),
        Usage::Print { secret } => {
            let script =
                format!("<script nonce=\"{secret}\">addEventListener(\"load\", () => print())</script>\n");
            (NO_ADDRESS.into(), script, format!("; script-src 'nonce-{secret}'"))
        }
    };
    let mut body = Writer::new(load);
    match page.body {
        Body::Plain(text) => body.plain(text),
        Body::Document(document) => body.blocks(&document.blocks),
    }
    let (style, body, tab) = (include_str!("page.css"), body.done(), page.tab_width);
    format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" \
         content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'{allowed}\">\n\
         <title>{title}</title>\n<style>\n{style}pre {{ tab-size: {tab}; }}\n{rule}</style>\n{script}\
         </head>\n<body>\n{body}</body>\n</html>\n"
    )
}

/// ブラウザは、頼まなければ、開いたファイルの場所を下に印刷する。使う人の名前の入ったフォルダが、紙に残る。
/// ページの余白に書けないブラウザ (Firefox など) には効かず、印刷の画面で見出しを切ってもらう。
const NO_ADDRESS: &str = "@page { @bottom-left { content: \"\"; } }\n";

/// 紙の大きさと余白、そこに入れる文字。
fn page_rule(layout: &Layout, title: &str) -> String {
    let Layout { width, height, margin, has_header } = layout;
    if !has_header {
        return format!("@page {{ size: {width}mm {height}mm; margin: {margin}mm; }}\n");
    }
    // 上と下には文字が入るだけ空ける
    let tall = margin.max(HEADER_MARGIN);
    let title = quoted(title);
    format!(
        "@page {{ size: {width}mm {height}mm; margin: {tall}mm {margin}mm; \
         @top-right {{ content: {title}; }} \
         @bottom-center {{ content: counter(page) \" / \" counter(pages); }} }}\n"
    )
}

/// CSS の文字列。`<` も番号で書くので、`</style>` で抜け出せない。
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\0' => {}
            '"' | '\\' | '<' | '\u{1}'..='\u{1f}' | '\u{7f}' => out += &format!("\\{:x} ", c as u32),
            _ => out.push(c),
        }
    }
    out + "\""
}
