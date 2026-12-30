//! 描く側 (usvg) が再帰でたどる深さと、描く要素の数を、描く前に数える。
//!
//! 参照が輪になっていると、数百バイトの SVG でもスタックを使い切り、編集器ごと落とす。描く側が自分で切るのは、同じ種類の
//! 参照が 2 つまでで戻る輪だけ。ここでは、要素から要素への矢印 (入れ子と参照) をすべて並べ、上から順にたどる。
//!
//! どの要素に効くか読み切れない参照は、効くかもしれない要素のすべてに付ける。少なく数えると、落ちる。

mod css;
mod graph;

use std::collections::{HashMap, HashSet};

use constants::preview::MAX_DRAWING_LINKS;

use super::markup::{Piece, Tag, each_piece, plain};
use css::{Rules, Way, Written, id};
use graph::{Arrow, Element, Graph, Kind, Shape};

/// 描く側が再帰する深さ。輪があるか、描くとスタックかメモリに収まらないか、書き方が分からなければ `None`。
pub(super) fn levels(svg: &str) -> Option<usize> {
    let mut elements = Elements { rules: Rules::of(svg)?, ..Elements::default() };
    let mut is_known = true;
    each_piece(svg, &mut |piece| {
        if let Piece::Open(tag) = piece {
            is_known = is_known && elements.add(&tag).is_some();
        }
    })?;
    if is_known { elements.graph()?.levels() } else { None }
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

/// 印を置く角の数の上限。角の 1 つには、少なくとも数が 1 つか、閉じる印が要る。
fn corners(tag: &Tag<'_>) -> u32 {
    /// 丸い角は、いくつかの曲線に分かれる。
    const ROUND: u32 = 32;
    if matches!(tag.name, "rect" | "circle" | "ellipse") {
        return ROUND;
    }
    let of = |text: &str| {
        let (mut count, mut is_number, mut has_point) = (0u32, false, false);
        for byte in text.bytes() {
            let is_part = byte.is_ascii_digit() || byte == b'.';
            let is_new = is_part && (!is_number || byte == b'.' && has_point);
            count += u32::from(is_new || matches!(byte, b'z' | b'Z'));
            has_point = byte == b'.' || has_point && is_part && !is_new;
            is_number = is_part;
        }
        count
    };
    let paths = tag.attributes.iter().filter(|a| matches!(a.name, "d" | "points"));
    paths.map(|a| of(a.value)).max().unwrap_or(0).max(1)
}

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
    borrows: bool,
}

/// 名前を指すもの。
struct Link {
    from: Element,
    to: Name,
    kind: Kind,
    /// 囲んでいる `<marker>`。これ自身を指していれば、たどらない。
    inside: Option<Element>,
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
    /// 要素と、入れ子の矢印。
    found: Graph,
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
        let element = self.found.shapes.len() as Element;
        while self.outers.len() > tag.depth {
            self.passed.truncate(self.outers.pop()?.passed);
        }
        let marker = self.outers.last().and_then(|outer| outer.marker);
        if let Some(outer) = self.outers.last() {
            let kind = if is_aside(tag.name) { Kind::Aside } else { Kind::Child };
            self.found.arrows.push(Arrow { from: outer.element, to: element, kind });
        }

        // 描く側は、名前空間の違う同じ名前のうち、先に書かれたものを使う。どれが使われてもよいように、すべて覚える
        let (mut ids, mut classes, mut written) = (Vec::new(), Vec::new(), Written::default());
        let is_copy = tag.name == "use";
        for attribute in &tag.attributes {
            let value = || plain(attribute.value);
            match attribute.name {
                "id" => ids.push(value()?.into_owned()),
                "class" => classes.push(value()?.into_owned()),
                "style" => written.declarations(&value()?),
                "href" if follows_href(tag.name) => {
                    if let Some(target) = value()?.trim_start().strip_prefix('#') {
                        let to = self.name(id(target));
                        let kind = if is_copy { Kind::Copy } else { Kind::Refer(Way::Own) };
                        self.links.push(Link { from: element, to, kind, inside: None });
                    }
                }
                other => {
                    if let Some(way) = Way::of(other) {
                        written.attribute(way, &value()?);
                    }
                }
            }
        }
        if !self.rules.is_empty() {
            for rule in self.rules.matching(tag.name, &ids, &classes) {
                self.copied += rule.links.len();
                (self.copied <= MAX_DRAWING_LINKS).then_some(())?;
                written.extend(rule);
            }
        }
        for whole in &ids {
            let name = self.name(id(whole));
            if self.named[name as usize].last() != Some(&element) {
                self.named[name as usize].push(element);
            }
            self.shared.extend(marker);
        }

        let borrows = written.borrows || self.outers.last().is_some_and(|outer| outer.borrows);
        let (is_painted, corners) = (is_painted(tag.name), corners(tag));
        self.found.shapes.push(Shape { is_painted, corners, inherits: written.inherits, borrows, is_copy });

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
        let used = if is_painted { &self.passed[..] } else { &[] };
        self.copied += own.len() + used.len();
        (self.copied <= MAX_DRAWING_LINKS).then_some(())?;
        let kind = Kind::Refer(Way::Own);
        self.links.extend(own.iter().map(|to| Link { from: element, to: *to, kind, inside: None }));
        self.links.extend(used.iter().map(|(way, to)| {
            let inside = marker.filter(|_| way.is_marker());
            Link { from: element, to: *to, kind: Kind::Refer(*way), inside }
        }));
        let marker = if tag.name == "marker" { Some(element) } else { marker };
        self.outers.push(Outer { element, passed, own, marker, borrows });
        Some(())
    }

    /// 入れ子と参照のすべて。多すぎれば `None`。
    fn graph(self) -> Option<Graph> {
        let mut graph = self.found;
        let most = graph.arrows.len() + MAX_DRAWING_LINKS;
        for Link { from, to, kind, inside } in self.links {
            let targets = &self.named[to as usize];
            // 線がほかから使われなければ、描く側は、ここへ必ず囲んでいる印から来て、止まる
            if inside.is_some_and(|marker| targets[..] == [marker] && !self.shared.contains(&marker)) {
                continue;
            }
            (graph.arrows.len() + targets.len() <= most).then_some(())?;
            graph.arrows.extend(targets.iter().map(|to| Arrow { from, to: *to, kind }));
        }
        Some(graph)
    }
}
