//! 置換。問い合わせ置換も一括の置換も、ここの同じ探し方と同じ展開を使う。

use std::ops::Range;

use text::{Match, Pattern, Text};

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

    /// `\&` は一致の全体、`\1`〜`\9` はグループ、`\\` は `\`。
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
                Some('\\') => {
                    text.push('\\');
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

/// `range` の中のすべての一致を置き換えた文字と、その件数。
pub(crate) fn replace_all(
    text: &Text,
    range: Range<usize>,
    pattern: &Pattern,
    with: &Template,
) -> (String, usize) {
    let source = text.slice(range);
    let mut out = String::with_capacity(source.len());
    let (mut copied, mut count) = (0, 0);
    for m in pattern.matches_in(&source) {
        out.push_str(&source[copied..m.start]);
        out.push_str(&with.expand(pattern, &source, m.start));
        copied = m.end;
        count += 1;
    }
    out.push_str(&source[copied..]);
    (out, count)
}

/// 1 件ずつ尋ねる置換の途中。
#[derive(Debug)]
pub(crate) struct QueryReplace {
    pub pattern: Pattern,
    pub template: Template,
    pub label: String,
    pub at: Match,
    pub done: usize,
}

impl QueryReplace {
    /// `from` 以後の最初の一致。`from` での空の一致は、直前に扱ったものなら飛ばす。
    pub fn find(text: &Text, pattern: &Pattern, from: usize, skip_empty: bool) -> Option<Match> {
        let found = pattern.find_forward(text, from)?;
        if skip_empty && found.is_empty() && found.start == from {
            return pattern.find_forward(text, text.next_grapheme(from)?);
        }
        Some(found)
    }

    pub fn replacement(&self, text: &Text) -> String {
        self.template.expand(&self.pattern, &text.slice(0..text.len()), self.at.start)
    }
}
