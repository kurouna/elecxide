//! 描く側 (usvg) が再帰でたどる深さと、描く要素の数を、描く前に数える。
//!
//! 参照が輪になっていると、数百バイトの SVG でもスタックを使い切り、編集器ごと落とす。描く側が自分で切るのは、同じ種類の
//! 参照が 2 つまでで戻る輪だけ。ここでは、要素から要素への矢印 (入れ子と参照) をすべて並べ、上から順にたどる。
//!
//! どの要素に効くか読み切れない参照は、効くかもしれない要素のすべてに付ける。少なく数えると、落ちる。

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use constants::preview::{MAX_DRAWING_ELEMENTS, MAX_DRAWING_LEVELS, MAX_DRAWING_LINKS};

use super::markup::{Tag, each_tag};

/// 輪が無く、描いてもスタックとメモリに収まるか。書き方の分からないものは `false`。
pub(super) fn is_bounded(svg: &str) -> bool {
    let Some(rules) = rules(svg) else { return false };
    let mut elements = Elements { rules, ..Elements::default() };
    let mut is_known = true;
    let read = each_tag(svg, &mut |tag| is_known = is_known && elements.add(&tag).is_some());
    read.is_some() && is_known && elements.arrows().is_some_and(|(count, arrows)| is_shallow(count, &arrows))
}

/// 参照の効き方。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// 書かれた要素だけ (`mask`)。
    Own,
    /// 内側の要素にも (`fill`)。
    Passed,
    /// 内側の要素にも。描く側は、`<marker>` の中で同じ `<marker>` に出会うと止まる。
    Marker,
}

/// 描く側が参照を読む属性。
fn way(name: &str) -> Option<Way> {
    match name {
        "mask" | "clip-path" | "filter" => Some(Way::Own),
        "fill" | "stroke" => Some(Way::Passed),
        "marker" | "marker-start" | "marker-mid" | "marker-end" => Some(Way::Marker),
        _ => None,
    }
}

/// 書かれた所では描かれず、指されたときに描かれる要素。
fn is_aside(name: &str) -> bool {
    let is_shape = matches!(name, "defs" | "symbol" | "mask" | "clipPath" | "pattern" | "marker");
    is_shape || matches!(name, "filter" | "linearGradient" | "radialGradient")
}

/// 受け継いだ色や印を使う要素か。知らない要素は、使うものとする。
fn is_painted(name: &str) -> bool {
    let is_group = matches!(name, "svg" | "g" | "switch");
    let is_note = matches!(name, "stop" | "style" | "script" | "title" | "desc" | "metadata");
    !(is_group || is_note || is_aside(name) || name.starts_with("fe"))
}

/// `href` の先をたどる要素。`<a>` や `<animate>` の行き先は、描くことに関わらない。
fn follows_href(name: &str) -> bool {
    matches!(name, "use" | "textPath" | "pattern" | "filter" | "linearGradient" | "radialGradient")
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
fn id(text: &str) -> &str {
    text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')')).next().unwrap_or_default()
}

/// 文字参照を戻したもの。分からないものがあれば `None`。
fn plain(text: &str) -> Option<Cow<'_, str>> {
    let Some((head, rest)) = text.split_once('&') else { return Some(text.into()) };
    let mut whole = head.to_owned();
    for part in rest.split('&') {
        let (name, after) = part.split_once(';')?;
        let number = |digits, radix| u32::from_str_radix(digits, radix).ok().and_then(char::from_u32);
        whole.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => match name.strip_prefix('#')? {
                digits if digits.starts_with('x') => number(&digits[1..], 16)?,
                digits => number(digits, 10)?,
            },
        });
        whole.push_str(after);
    }
    Some(whole.into())
}

/// 1 つの要素か規則に書かれた参照。
#[derive(Clone, Debug, Default)]
struct Written {
    links: Vec<(Way, String)>,
    /// すぐ外側の要素の [`Way::Own`] を、名指しで受け継ぐ。
    inherits: bool,
}

impl Written {
    fn is_empty(&self) -> bool {
        self.links.is_empty() && !self.inherits
    }

    fn attribute(&mut self, way: Way, value: &str) {
        self.links.extend(urls(value).map(|id| (way, id.to_owned())));
        self.inherits |= way == Way::Own && value.trim() == "inherit";
    }

    /// 宣言の並び。`;` は注釈や文字列の中にもあるので、名前のすぐ後ろに `url(` が続くときだけ、名前を信じる。
    fn declarations(&mut self, text: &str) {
        let has_note = text.contains("/*");
        for part in text.split(';') {
            let (name, value) = part.split_once(':').unwrap_or_default();
            let way = way(name.trim()).filter(|_| value.trim_start().starts_with("url("));
            let ways = way.map_or(vec![Way::Own, Way::Passed], |way| vec![way]);
            for id in urls(part) {
                self.links.extend(ways.iter().map(|way| (*way, id.to_owned())));
            }
            self.inherits |= part.contains("inherit")
                && (has_note || ["mask", "clip-path", "filter"].iter().any(|name| part.contains(name)));
        }
    }

    fn extend(&mut self, other: &Self) {
        self.links.extend_from_slice(&other.links);
        self.inherits |= other.inherits;
    }
}

/// `<style>` の規則。選ぶ条件のうち、いちばん内側の要素の、名前か種類だけを見る。残りの条件は、当たる要素を減らすだけ。
#[derive(Default)]
struct Rules {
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

fn rules(svg: &str) -> Option<Rules> {
    let mut rules = Rules::default();
    if !svg.contains("style") {
        return Some(rules);
    }
    each_tag(svg, &mut |tag| {
        if tag.name == "style" {
            each_text(content(svg, &tag), &mut |css| rules.read(css));
        }
    })?;
    (rules.copied <= MAX_DRAWING_LINKS).then_some(rules)
}

/// 開きタグの後ろ。
fn content<'a>(svg: &'a str, tag: &Tag<'a>) -> &'a str {
    let named = tag.name.as_ptr() as usize - svg.as_ptr() as usize + tag.name.len();
    let (inside, rest) =
        svg[tag.attributes.last().map_or(named, |last| last.at.end)..].split_once('>').unwrap_or_default();
    if inside.ends_with('/') { "" } else { rest }
}

/// 次の要素か閉じタグまでの文字。間の注釈で分かれたものは、別々に渡す。
fn each_text(mut rest: &str, visit: &mut dyn FnMut(&str)) {
    let mut text = String::new();
    loop {
        let (head, after) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
        // 分からない文字参照があれば、描く側も読めない
        text.push_str(&plain(head).unwrap_or_default());
        if let Some(raw) = after.strip_prefix("<![CDATA[") {
            let (raw, after) = raw.split_once("]]>").unwrap_or((raw, ""));
            text.push_str(raw);
            rest = after;
            continue;
        }
        visit(&std::mem::take(&mut text));
        let Some(note) = after.strip_prefix("<!--").and_then(|note| note.split_once("-->")) else { return };
        rest = note.1;
    }
}

impl Rules {
    /// 描く側 (simplecss) は、誤りのある所で読み方を変える。`{` と `}` がどう読んでも同じ所にあるときだけ、規則に分ける。
    fn read(&mut self, css: &str) {
        if !css.contains("url(") && !css.contains("inherit") {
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

    /// 当たるかもしれない規則。
    fn of(&self, name: &str, id: Option<&str>, classes: &str) -> impl Iterator<Item = &Written> {
        let classes = classes.split_whitespace().map(|class| Selector::Class(class.to_owned()));
        let id = id.map(|id| Selector::Id(id.to_owned()));
        let keys = [Selector::Any, Selector::Type(name.to_owned())].into_iter().chain(id).chain(classes);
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
    let mut head = head.trim_start();
    while let Some((_, rest)) = head.strip_prefix("/*").and_then(|note| note.split_once("*/")) {
        head = rest.trim_start();
    }
    // 引用符の中に区切りと同じ文字があると、分ける所を間違える
    let parts: Vec<&str> = head.split(['"', '\'']).collect();
    if parts.len().is_multiple_of(2) || !parts.iter().skip(1).step_by(2).all(|quoted| is_simple(quoted)) {
        return vec![Selector::Any];
    }
    let head = parts.concat();
    let head = head.rsplit(';').next().unwrap_or_default();
    let innermost = |one: &str| {
        let last =
            one.split(|c: char| c.is_whitespace() || matches!(c, '>' | '+')).rfind(|part| !part.is_empty());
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

/// 要素の番号。文書に現れる順。
type Element = u32;
/// 参照の指す名前の番号。
type Name = u32;

/// 開いている要素。
struct Outer {
    element: Element,
    /// この要素より外で書かれた、内側にも効くものの数。
    passed: usize,
    own: Vec<Name>,
    /// いちばん近い `<marker>`。
    marker: Option<Element>,
}

/// 名前を指すもの。
struct Link {
    from: Element,
    to: Name,
    /// 囲んでいる `<marker>`。これ自身を指していれば、たどらない。
    inside: Option<Element>,
}

/// たどる向き。
struct Arrow {
    from: Element,
    to: Element,
    /// 描かれる要素の数に入れる。
    is_drawn: bool,
}

#[derive(Default)]
struct Elements {
    rules: Rules,
    outers: Vec<Outer>,
    /// 今の所に、外側から効いているもの。
    passed: Vec<(Way, Name)>,
    names: HashMap<String, Name>,
    /// 名前ごとの、その名前の要素。
    named: Vec<Vec<Element>>,
    count: Element,
    nested: Vec<Arrow>,
    links: Vec<Link>,
    /// 参照を写した回数。小さなファイルでも、要素の数と規則の数を掛けたものになる。
    copied: usize,
    /// 中に、名前の付いた要素のある `<marker>`。
    shared: HashSet<Element>,
}

impl Elements {
    fn name(&mut self, id: &str) -> Name {
        if let Some(name) = self.names.get(id) {
            return *name;
        }
        let name = self.named.len() as Name;
        self.names.insert(id.to_owned(), name);
        self.named.push(Vec::new());
        name
    }

    /// 参照が多すぎるか、分からない書き方なら `None`。
    fn add(&mut self, tag: &Tag<'_>) -> Option<()> {
        let element = self.count;
        self.count += 1;
        while self.outers.len() > tag.depth {
            self.passed.truncate(self.outers.pop()?.passed);
        }
        let marker = self.outers.last().and_then(|outer| outer.marker);
        if let Some(outer) = self.outers.last() {
            self.nested.push(Arrow { from: outer.element, to: element, is_drawn: !is_aside(tag.name) });
        }

        let (mut id_of, mut classes, mut written) = (None, Cow::default(), Written::default());
        for attribute in &tag.attributes {
            let value = || plain(attribute.value);
            match attribute.name {
                "id" => id_of = Some(value()?),
                "class" => classes = value()?,
                "style" => written.declarations(&value()?),
                "href" if follows_href(tag.name) => {
                    if let Some(target) = value()?.trim_start().strip_prefix('#') {
                        let to = self.name(id(target));
                        self.links.push(Link { from: element, to, inside: None });
                    }
                }
                other => {
                    if let Some(way) = way(other) {
                        written.attribute(way, &value()?);
                    }
                }
            }
        }
        if !self.rules.found.is_empty() {
            for rule in self.rules.of(tag.name, id_of.as_deref(), &classes) {
                self.copied += rule.links.len();
                (self.copied <= MAX_DRAWING_LINKS).then_some(())?;
                written.extend(rule);
            }
        }
        if let Some(whole) = id_of {
            let name = self.name(id(&whole));
            self.named[name as usize].push(element);
            self.shared.extend(marker);
        }

        let passed = self.passed.len();
        let mut own = match self.outers.last() {
            Some(outer) if written.inherits => outer.own.clone(),
            _ => Vec::new(),
        };
        for (way, target) in written.links {
            let name = self.name(&target);
            match way {
                Way::Own => own.push(name),
                _ => self.passed.push((way, name)),
            }
        }
        let used = if is_painted(tag.name) { &self.passed[..] } else { &[] };
        self.copied += own.len() + used.len();
        (self.copied <= MAX_DRAWING_LINKS).then_some(())?;
        self.links.extend(own.iter().map(|to| Link { from: element, to: *to, inside: None }));
        self.links.extend(used.iter().map(|(way, to)| {
            let inside = marker.filter(|_| *way == Way::Marker);
            Link { from: element, to: *to, inside }
        }));
        let marker = if tag.name == "marker" { Some(element) } else { marker };
        self.outers.push(Outer { element, passed, own, marker });
        Some(())
    }

    /// 入れ子と参照のすべて。多すぎれば `None`。
    fn arrows(self) -> Option<(Element, Vec<Arrow>)> {
        let mut arrows = self.nested;
        let most = arrows.len() + MAX_DRAWING_LINKS;
        for Link { from, to, inside } in self.links {
            let targets = &self.named[to as usize];
            // 線がほかから使われなければ、描く側は、ここへ必ず囲んでいる印から来て、止まる
            if inside.is_some_and(|marker| targets[..] == [marker] && !self.shared.contains(&marker)) {
                continue;
            }
            (arrows.len() + targets.len() <= most).then_some(())?;
            arrows.extend(targets.iter().map(|to| Arrow { from, to: *to, is_drawn: true }));
        }
        Some((self.count, arrows))
    }
}

/// 指すものをすべてたどり終えた要素から順に、深さと、描かれる回数を足していく。輪があると、たどり終えない。
fn is_shallow(count: Element, arrows: &[Arrow]) -> bool {
    #[derive(Clone, Default)]
    struct Place {
        /// まだたどっていない、ここを指すものの数。
        waits: u32,
        level: usize,
        times: u64,
        /// ここから出る矢印の、`order` の中での始まり。
        start: usize,
    }
    let mut places = vec![Place::default(); count as usize + 1];
    for arrow in arrows {
        places[arrow.to as usize].waits += 1;
        places[arrow.from as usize + 1].start += 1;
    }
    for i in 1..places.len() {
        places[i].start += places[i - 1].start;
    }
    let mut order = vec![0u32; arrows.len()];
    let mut next: Vec<usize> = places.iter().map(|place| place.start).collect();
    for (i, arrow) in arrows.iter().enumerate() {
        let at = &mut next[arrow.from as usize];
        order[*at] = i as u32;
        *at += 1;
    }
    let mut ready: Vec<usize> = (0..count as usize).filter(|i| places[*i].waits == 0).collect();
    ready.iter().for_each(|i| (places[*i].level, places[*i].times) = (1, 1));
    let (mut seen, mut drawn) = (0, 0u64);
    while let Some(from) = ready.pop() {
        let Place { level, times, start, .. } = places[from];
        seen += 1;
        drawn = drawn.saturating_add(times);
        if level > MAX_DRAWING_LEVELS || drawn > MAX_DRAWING_ELEMENTS as u64 {
            return false;
        }
        for i in &order[start..places[from + 1].start] {
            let arrow = &arrows[*i as usize];
            let to = &mut places[arrow.to as usize];
            to.level = to.level.max(level + 1);
            to.times = to.times.saturating_add(if arrow.is_drawn { times } else { 0 });
            to.waits -= 1;
            if to.waits == 0 {
                ready.push(arrow.to as usize);
            }
        }
    }
    seen == count as usize
}
