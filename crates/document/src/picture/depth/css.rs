//! 要素と `<style>` に書かれた参照。
//!
//! どの要素に効くか読み切れない参照は、効くかもしれない要素のすべてに付ける。

use std::collections::HashMap;

use constants::preview::MAX_DRAWING_LINKS;

use super::super::markup::{Piece, each_piece, plain};

/// 参照の効き方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Way {
    /// 書かれた要素だけ (`mask`)。
    Own,
    /// 内側の要素にも (`fill`)。
    Paint,
    /// 内側の要素の、線の端に。描く側は、`<marker>` の中で同じ `<marker>` に出会うと止まる。
    End,
    /// 内側の要素の、線の角ごとに。止まり方は [`Way::End`] と同じ。
    Corner,
    /// 名前を読み切れないもの。内側の要素に、いちばん多く効くものとする。
    Unknown,
}

impl Way {
    /// 描く側が参照を読む属性。
    pub fn of(name: &str) -> Option<Self> {
        match name {
            "mask" | "clip-path" | "filter" => Some(Self::Own),
            "fill" | "stroke" => Some(Self::Paint),
            "marker-start" | "marker-end" => Some(Self::End),
            "marker" | "marker-mid" => Some(Self::Corner),
            _ => None,
        }
    }

    pub fn is_marker(self) -> bool {
        matches!(self, Self::End | Self::Corner)
    }
}

/// CSS の空白。ほかの空白は、名前の中の文字として読まれる。
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

/// `url(…)` の指す名前。
fn urls(text: &str) -> impl Iterator<Item = &str> {
    text.split("url(").skip(1).filter_map(|rest| {
        let rest = rest.trim_start();
        let rest = rest.strip_prefix(['"', '\'']).unwrap_or(rest);
        rest.trim_start().strip_prefix('#').map(id)
    })
}

/// 書く所によって名前の終わりの決まりが違うので、いちばん短く切ってそろえる。違う名前が同じになることはあっても、
/// 同じ名前が別のものになることはない。
pub(super) fn id(text: &str) -> &str {
    text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')')).next().unwrap_or_default()
}

/// 1 つの要素か規則に書かれた参照。
#[derive(Clone, Debug, Default)]
pub(super) struct Written {
    pub links: Vec<(Way, String)>,
    /// すぐ外側の要素の [`Way::Own`] を、名指しで受け継ぐ。
    pub inherits: bool,
    /// 印や写しを使う側の色を借りる (`context-fill`)。内側の要素にも効く。
    pub borrows: bool,
}

impl Written {
    fn is_empty(&self) -> bool {
        self.links.is_empty() && !self.inherits && !self.borrows
    }

    pub fn attribute(&mut self, way: Way, value: &str) {
        self.links.extend(urls(value).map(|id| (way, id.to_owned())));
        self.inherits |= way == Way::Own && value.trim() == "inherit";
        self.borrows |= way == Way::Paint && value.contains("context-");
    }

    /// 宣言の並び。`;` は文字列の中にもあるので、名前のすぐ後ろに `url(` が続くときだけ、名前を信じる。
    pub fn declarations(&mut self, text: &str) {
        // 注釈があると、宣言に見えるものが注釈の中かもしれない
        let has_note = text.contains("/*");
        for part in text.split(';') {
            let (name, value) = part.split_once(':').unwrap_or_default();
            let way = Way::of(name.trim()).filter(|_| !has_note && value.trim_start().starts_with("url("));
            let ways = way.map_or(vec![Way::Own, Way::Unknown], |way| vec![way]);
            for id in urls(part) {
                self.links.extend(ways.iter().map(|way| (*way, id.to_owned())));
            }
            self.inherits |= part.contains("inherit")
                && (has_note || ["mask", "clip-path", "filter"].iter().any(|name| part.contains(name)));
            self.borrows |= part.contains("context-");
        }
    }

    pub fn extend(&mut self, other: &Self) {
        self.links.extend_from_slice(&other.links);
        self.inherits |= other.inherits;
        self.borrows |= other.borrows;
    }
}

/// `<style>` の規則。選ぶ条件のうち、いちばん内側の要素の、名前か種類だけを見る。残りの条件は、当たる要素を減らすだけ。
#[derive(Default)]
pub(super) struct Rules {
    found: HashMap<Selector, Written>,
    /// 参照を写した回数。1 つの規則でも、条件の数と参照の数を掛けたものになる。
    copied: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Selector {
    Any,
    Type(String),
    Class(String),
    Id(String),
}

impl Rules {
    /// 参照が多すぎるか、分からない書き方なら `None`。
    ///
    /// 描く側は、分かれた文字のうち最初のものだけを読む。どれを読むことになってもよいように、ここではすべて読む。
    pub fn of(svg: &str) -> Option<Self> {
        let mut rules = Self::default();
        if !svg.contains("style") {
            return Some(rules);
        }
        let mut text: Option<String> = None;
        let mut is_known = true;
        each_piece(svg, &mut |piece| {
            match (&mut text, &piece) {
                (Some(text), Piece::Raw(raw)) => return text.push_str(raw),
                (Some(text), Piece::Text(raw)) => {
                    return match plain(raw) {
                        Some(plain) => text.push_str(&plain),
                        None => is_known = false,
                    };
                }
                (Some(text), _) => rules.read(&std::mem::take(text)),
                (None, _) => {}
            }
            match piece {
                Piece::Open(tag) => text = (tag.name == "style").then(String::new),
                Piece::Close => text = None,
                Piece::Break | Piece::Text(_) | Piece::Raw(_) => {}
            }
        })?;
        (is_known && rules.copied <= MAX_DRAWING_LINKS).then_some(rules)
    }

    /// 描く側 (simplecss) は、誤りのある所で読み方を変える。`{` と `}` がどう読んでも同じ所にあるときだけ、規則に分ける。
    fn read(&mut self, css: &str) {
        if !["url(", "inherit", "context-"].iter().any(|word| css.contains(word)) {
            return;
        }
        let Some(marks) = braces(css) else { return self.add(vec![Selector::Any], css) };
        let (mut from, mut chosen) = (0, None);
        for at in marks.into_iter().chain([css.len()]) {
            let part = &css[from..at];
            if let Some(selectors) = chosen.take() {
                self.add(selectors, part);
            }
            chosen = css[at..].starts_with('{').then(|| selectors(part));
            from = css.len().min(at + 1);
        }
    }

    fn add(&mut self, selectors: Vec<Selector>, declarations: &str) {
        let mut written = Written::default();
        written.declarations(declarations);
        self.copied += selectors.len() * written.links.len();
        if !written.is_empty() && self.copied <= MAX_DRAWING_LINKS {
            selectors.into_iter().for_each(|one| self.found.entry(one).or_default().extend(&written));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    /// 当たるかもしれない規則。
    pub fn matching(&self, name: &str, ids: &[String], classes: &[String]) -> impl Iterator<Item = &Written> {
        let classes = classes.iter().flat_map(|names| names.split(is_space));
        let classes = classes.map(|class| Selector::Class(class.to_owned()));
        let ids = ids.iter().map(|id| Selector::Id(id.clone()));
        let keys = [Selector::Any, Selector::Type(name.to_owned())].into_iter().chain(ids).chain(classes);
        keys.filter_map(|key| self.found.get(&key))
    }
}

/// 注釈や文字列の外にある `{` と `}`。中にもあるなら、どこで規則が分かれるか決められないので `None`。
fn braces(css: &str) -> Option<Vec<usize>> {
    let bytes = css.as_bytes();
    let (mut found, mut at) = (Vec::new(), 0);
    while let Some(&byte) = bytes.get(at) {
        let rest = &css[at..];
        let len = match byte {
            b'{' | b'}' => {
                found.push(at);
                None
            }
            b'/' if rest.starts_with("/*") => rest[2..].find("*/").map(|end| end + 4).or(Some(rest.len())),
            b'(' => rest.find(')').map(|end| end + 1).or(Some(rest.len())),
            b'"' | b'\'' => {
                let is_end = |i: usize| bytes[at + i] == byte && bytes[at + i - 1] != b'\\';
                Some((1..rest.len()).find(|i| is_end(*i)).map_or(rest.len(), |end| end + 1))
            }
            _ => None,
        };
        if len.is_some_and(|len| rest[..len].contains(['{', '}'])) {
            return None;
        }
        // 1 文字の途中から切らない
        at += len.unwrap_or_else(|| rest.chars().next().map_or(1, char::len_utf8));
    }
    Some(found)
}

/// 規則の頭から、それぞれの条件のいちばん内側の要素。読み切れないものは [`Selector::Any`]。
fn selectors(head: &str) -> Vec<Selector> {
    let is_simple = |text: &str| text.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
    let mut head = head.trim_start_matches(is_space);
    while let Some((_, rest)) = head.strip_prefix("/*").and_then(|note| note.split_once("*/")) {
        head = rest.trim_start_matches(is_space);
    }
    // 引用符の中に区切りと同じ文字があると、分ける所を間違える
    let parts: Vec<&str> = head.split(['"', '\'']).collect();
    if parts.len().is_multiple_of(2) || !parts.iter().skip(1).step_by(2).all(|quoted| is_simple(quoted)) {
        return vec![Selector::Any];
    }
    let head = parts.concat();
    let head = head.rsplit(';').next().unwrap_or_default();
    let innermost = |one: &str| {
        let last = one.split(|c: char| is_space(c) || matches!(c, '>' | '+')).rfind(|part| !part.is_empty());
        let last = last.and_then(|last| last.split(['[', ':']).next()).unwrap_or_default();
        let (kind, rest) = last.split_at(last.find(['#', '.']).unwrap_or(last.len()));
        let names: Vec<&str> = rest.split(['#', '.']).skip(1).collect();
        if last.is_empty() || !is_simple(kind) || names.iter().any(|name| name.is_empty() || !is_simple(name))
        {
            return Selector::Any;
        }
        let id = rest.split_once('#').and_then(|(_, id)| id.split(['#', '.']).next());
        match (id, names.first()) {
            (Some(id), _) => Selector::Id(id.to_owned()),
            (None, Some(class)) => Selector::Class((*class).to_owned()),
            (None, None) => Selector::Type(kind.to_owned()),
        }
    };
    head.split(',').map(innermost).collect()
}
