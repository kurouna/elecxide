//! 置換。問い合わせ置換も一括の置換も、ここの同じ探し方と同じ展開を使う。

use std::ops::Range;

use constants::search::ASKED_CHARS;
use text::{Match, Pattern, Text, shorten};

use crate::model::marks::Span;
use crate::search::sweep::Sweep;

/// 問いに出す、置き換える前か後の文字。1 行に収め、長ければ切る。
pub(crate) fn asked_name(s: &str) -> String {
    if s.is_empty() { "(nothing)".into() } else { shorten(&s.replace('\n', "\\n"), ASKED_CHARS) }
}

/// 置き換える文字。正規表現では `\1` や `\&` を一致した文字に開く。
#[derive(Clone, Debug)]
pub(crate) struct Template(Vec<Part>);

#[derive(Clone, Debug)]
enum Part {
    Text(String),
    Group(usize),
}

impl Template {
    pub fn literal(s: &str) -> Self {
        Self(vec![Part::Text(s.to_owned())])
    }

    /// `\&` は一致の全体、`\1`〜`\9` はグループ、`\\` は `\`、`\n` は改行、`\t` はタブ。
    pub fn parse(s: &str, groups: usize) -> Result<Self, String> {
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                text.push(c);
                continue;
            }
            let group = match chars.next() {
                Some(c @ ('\\' | 'n' | 't')) => {
                    text.push(match c {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                    continue;
                }
                Some('&') => 0,
                Some(d) if d.is_ascii_digit() => d as usize - '0' as usize,
                Some(other) => return Err(format!("Invalid use of \\{other} in replacement")),
                None => return Err("Trailing backslash in replacement".into()),
            };
            if group > groups {
                return Err(format!("No group \\{group} in the regexp"));
            }
            parts.push(Part::Text(std::mem::take(&mut text)));
            parts.push(Part::Group(group));
        }
        parts.push(Part::Text(text));
        Ok(Self(parts))
    }

    fn expand(&self, pattern: &Pattern, haystack: &str, at: usize) -> String {
        if let [Part::Text(s)] = &self.0[..] {
            return s.clone();
        }
        let captures = pattern.captures_at(haystack, at);
        let group = |n: usize| captures.as_ref().and_then(|c| c.get(n)).map_or("", |m| m.as_str());
        self.0
            .iter()
            .map(|p| match p {
                Part::Text(s) => s.as_str(),
                Part::Group(n) => group(*n),
            })
            .collect()
    }
}

/// `range` の中のすべての一致を置き換える編集。
pub(crate) fn replace_all(
    text: &Text,
    range: Range<usize>,
    pattern: &Pattern,
    with: &Template,
) -> Vec<(Range<usize>, String)> {
    // `\b` のように前の文字を見る式もあるので、1 文字前から渡す
    let start = text.floor(range.start.saturating_sub(1));
    let source = text.slice(start..range.end);
    let edit = |m: Match| (start + m.start..start + m.end, with.expand(pattern, &source, m.start));
    pattern.matches_from(&source, range.start - start).map(edit).collect()
}

/// `line` の行の中の、一致のすべて。どれも、置き換える前の行で決める。
pub(crate) fn matches_in_line(
    text: &Text,
    line: Range<usize>,
    pattern: &Pattern,
    with: &Template,
) -> Vec<(Match, Asked)> {
    let source = text.slice(line.clone());
    let ask = |m: Match| {
        let asked = Asked { was: source[m.clone()].to_owned(), with: with.expand(pattern, &source, m.start) };
        (line.start + m.start..line.start + m.end, asked)
    };
    pattern.matches_in(&source).map(ask).collect()
}

/// 1 件ずつ尋ねる置換の途中。
#[derive(Debug)]
pub(crate) struct QueryReplace {
    pub pattern: Pattern,
    pub template: Template,
    pub label: String,
    pub at: Span,
    pub asked: Asked,
    pub done: usize,
    /// grep の結果をファイルをまたいで置き換えているなら、その残り。
    pub sweep: Option<Box<Sweep>>,
}

/// 尋ねている一致の文字と、置き換える文字。
///
/// 前の一致を置き換えると、行の頭や語の境目が動くので、置き換える前の本文で決めておく。まとめて置き換えたときと同じになる。
#[derive(Debug)]
pub(crate) struct Asked {
    pub was: String,
    pub with: String,
}

impl QueryReplace {
    /// `from` 以後の最初の一致。`from` での空の一致は、直前に扱ったものなら飛ばす。
    pub fn find(
        text: &Text,
        pattern: &Pattern,
        template: &Template,
        from: usize,
        skip_empty: bool,
    ) -> Option<(Match, Asked)> {
        let mut at = pattern.find_forward(text, from)?;
        if skip_empty && at.is_empty() && at.start == from {
            // まとめて置き換えるときと同じく、1 文字ずつ進む
            at = pattern.find_forward(text, from + text.char_at(from)?.len_utf8())?;
        }
        // 前後の行の頭と終わりを条件にする正規表現もあるので、行ごと渡して展開する
        let start = text.line_start(text.line_of(at.start));
        let end = text.line_range(text.line_of(at.end)).end;
        let with = template.expand(pattern, &text.slice(start..end), at.start - start);
        let was = text.slice(at.clone()).into_owned();
        Some((at, Asked { was, with }))
    }

    /// 今の一致。尋ねている間に中身が変わっていれば `None`。
    pub fn current(&self, text: &Text) -> Option<Match> {
        self.asked.at(&self.at, text)
    }
}

impl Asked {
    /// 今の一致の所。中身が変わっていれば `None`。
    pub fn at(&self, at: &Span, text: &Text) -> Option<Match> {
        Some(at.range()).filter(|at| text.slice(at.clone()) == self.was)
    }
}
