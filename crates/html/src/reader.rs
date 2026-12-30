//! タグと文字の並びを、`Document` の木に組む。

use std::borrow::Cow;
use std::rc::Rc;

use constants::preview::MAX_DEPTH;
use document::{Align, Block, Content, Document, Item};
use memchr::memchr_iter;
use style::Face;

use crate::element::{HEADING, LASTING, Role, SECTION};
use crate::phrase::{Open, Phrase, is_space};
use crate::stack::{Reach, Stack};
use crate::table::{Cell, Row, laid_out};
use crate::token::{Tag, Token, Tokens};

/// 1 つのかたまりに付ける名前の数。木の深さになる。
const MAX_IDS: usize = 4;

pub fn read(source: &str) -> Document {
    // 書き出した道具が残した印は、文字ではない
    let source = source.trim_start_matches('\u{feff}');
    let mut reader = Reader {
        source,
        counted: (0, 0),
        stack: Stack::default(),
        levels: vec![Level::new(Kind::Root, 0)],
        look: Look::default(),
        outer_looks: Vec::new(),
        headings: Vec::new(),
        phrase: None,
        opened: Opened::default(),
        begun: None,
        code: None,
        ids: Vec::new(),
        link_bytes: source.len(),
    };
    let mut tokens = Tokens::new(source);
    loop {
        let at = tokens.at();
        let Some(token) = tokens.next() else { break };
        match token {
            Token::Text(text) => reader.text(&text, at),
            Token::Start(tag) => reader.start(tag, at, tokens.is_foreign()),
            Token::End(name) => reader.end(name),
            Token::Raw(_) | Token::Unfinished(_) => {}
        }
    }
    reader.finish()
}

/// 中にほかのかたまりを持つもの。
enum Kind {
    Root,
    Quote,
    List { first: Option<u64>, is_loose: bool, items: Vec<Item> },
    Item { check: Option<bool> },
    Table { rows: Vec<Row> },
    Row { align: Option<Align>, cells: Vec<Cell> },
    Cell { is_head: bool, align: Option<Align>, across: usize, down: usize },
}

struct Level {
    kind: Kind,
    line: usize,
    ids: Vec<String>,
    blocks: Vec<Block>,
}

impl Level {
    fn new(kind: Kind, line: usize) -> Self {
        Self { kind, line, ids: Vec::new(), blocks: Vec::new() }
    }
}

const FACES: [Face; 4] = [Face::Strong, Face::Emphasis, Face::Strike, Face::Code];

/// 今の所の文字に付く飾り。
#[derive(Clone, Default)]
struct Look {
    /// `LASTING` ごとの、開いている数。
    lasting: [usize; LASTING.len()],
    /// `FACES` ごとの、開いている要素の数。
    held: [usize; FACES.len()],
    link: Option<Rc<str>>,
}

impl Look {
    fn has(&self, face: usize) -> bool {
        let is_lasting = |((_, f), count): (&(&str, Face), &usize)| *f == FACES[face] && *count > 0;
        self.held[face] > 0 || LASTING.iter().zip(&self.lasting).any(is_lasting)
    }
}

/// 書いている途中の `Phrase` で始めてある飾り。
#[derive(Default)]
struct Opened {
    faces: [Option<Open>; FACES.len()],
    link: Option<Open>,
}

/// 書かれたとおりに見せるもの。
struct Raw {
    line: usize,
    /// 始めた要素の、`Reader::stack` での位置。
    at: usize,
    language: String,
    text: String,
    /// まだ何も読んでいない。
    is_fresh: bool,
}

struct Reader<'a> {
    source: &'a str,
    /// 数え終わった所と、その行。
    counted: (usize, usize),
    stack: Stack<'a>,
    /// 外側から順。空にはならない。
    levels: Vec<Level>,
    look: Look,
    /// 開いている欄ごとの、外の飾り。
    outer_looks: Vec<Look>,
    /// 開いている見出しの段階。
    headings: Vec<usize>,
    phrase: Option<Phrase>,
    opened: Opened,
    /// 始まったがまだ文字の無い、段落か見出しの行。
    begun: Option<usize>,
    code: Option<Raw>,
    /// まだ付ける相手の無い名前。
    ids: Vec<String>,
    /// 段落をまたぐリンクの行き先を、あと何バイト写してよいか。ふつうの文書は、元の大きさを超えない。
    link_bytes: usize,
}

impl<'a> Reader<'a> {
    /// `at` の行。前に尋ねた所より、後ろだけを尋ねる。
    fn line_of(&mut self, at: usize) -> usize {
        let (from, line) = self.counted;
        let line = line + memchr_iter(b'\n', &self.source.as_bytes()[from..at]).count();
        self.counted = (at, line);
        line
    }

    fn text(&mut self, text: &str, at: usize) {
        if self.stack.is_hidden() {
            return;
        }
        if let Some(code) = &mut self.code {
            // 始まりのタグの直後の改行は、書く人が折っただけのもの
            let text = if code.is_fresh { text.strip_prefix('\n').unwrap_or(text) } else { text };
            code.is_fresh = false;
            code.text.push_str(text);
        } else if text.chars().all(is_space) {
            self.phrase.iter_mut().for_each(|phrase| phrase.flow(text));
        } else {
            let written = &self.source.as_bytes()[at..];
            let space = written.iter().take_while(|b| is_space(char::from(**b))).count();
            let line = self.line_of(at + space);
            self.decorated(line).flow(text);
        }
    }

    /// 書かれていない文字を足す。
    fn say(&mut self, words: &str, line: usize) {
        match &mut self.code {
            Some(code) => code.text.push_str(words),
            None => self.decorated(line).flow(words),
        }
    }

    fn space(&mut self) {
        match &mut self.code {
            Some(code) => code.text.push(' '),
            None => self.phrase.iter_mut().for_each(|phrase| phrase.space(false)),
        }
    }

    /// 書いている途中の文字。今の飾りを始めてある。
    fn decorated(&mut self, line: usize) -> &mut Phrase {
        let line = self.begun.take().unwrap_or(line);
        let phrase = self.phrase.get_or_insert_with(|| Phrase::new(line));
        if let Some(to) = &self.look.link
            && self.opened.link.is_none()
            && let Some(left) = self.link_bytes.checked_sub(to.len())
        {
            self.link_bytes = left;
            self.opened.link = Some(phrase.begin_link(to.to_string()));
        }
        for (i, open) in self.opened.faces.iter_mut().enumerate() {
            if open.is_none() && self.look.has(i) {
                *open = Some(phrase.begin(FACES[i]));
            }
        }
        phrase
    }

    /// 付かなくなった飾りを終える。
    fn undecorate(&mut self) {
        let Some(phrase) = &mut self.phrase else { return };
        for (i, open) in self.opened.faces.iter_mut().enumerate() {
            if !self.look.has(i) {
                open.take().into_iter().for_each(|open| phrase.end(open));
            }
        }
    }

    fn set_link(&mut self, link: Option<Rc<str>>) {
        if let Some((phrase, open)) = self.phrase.as_mut().zip(self.opened.link.take()) {
            phrase.end(open);
        }
        self.look.link = link;
    }

    /// 飾る要素が、1 つ始まったか終わった。
    fn hold(&mut self, face: Face, is_start: bool) {
        for (_, held) in FACES.iter().zip(&mut self.look.held).filter(|(f, _)| **f == face) {
            *held = if is_start { *held + 1 } else { held.saturating_sub(1) };
        }
        self.undecorate();
    }

    /// 途中の文字を、段落か見出しとして置く。
    fn flush(&mut self) {
        self.begun = None;
        if let Some(code) = &mut self.code {
            if !code.text.is_empty() && !code.text.ends_with('\n') {
                code.text.push('\n');
            }
            return;
        }
        let Some(mut phrase) = self.phrase.take() else { return };
        let Opened { faces, link } = std::mem::take(&mut self.opened);
        faces.into_iter().chain([link]).flatten().for_each(|open| phrase.end(open));
        let line = phrase.line;
        match (phrase.contents(), self.headings.last()) {
            (Some(Content::Paragraph(text)), Some(level)) => {
                let content = Content::Heading { level: *level, text };
                self.place(line, content);
            }
            (Some(content), _) => self.place(line, content),
            (None, _) => {}
        }
    }

    /// 待っている名前を付けて置く。
    fn place(&mut self, line: usize, content: Content) {
        let mut ids = std::mem::take(&mut self.ids);
        let mut block = Block { line, id: ids.pop(), content };
        while let Some(id) = ids.pop() {
            block = Block { line, id: Some(id), content: Content::Group(vec![block]) };
        }
        self.add(block);
    }

    fn add(&mut self, block: Block) {
        // 表の中の、欄の外に書いたものは、表の前に出る
        let at = match &self.levels[..] {
            [.., table, row]
                if matches!((&table.kind, &row.kind), (Kind::Table { .. }, Kind::Row { .. })) =>
            {
                2
            }
            _ => 1,
        };
        let at = self.levels.len() - at;
        let level = &mut self.levels[at];
        match &mut level.kind {
            // 並びの中の、項目の外に書いたものは、前の項目に続ける
            Kind::List { items, .. } => match items.last_mut() {
                Some(item) => item.blocks.push(block),
                None => items.push(Item { line: block.line, check: None, blocks: vec![block] }),
            },
            _ => level.blocks.push(block),
        }
    }

    /// 返すのは、足した段の数。深すぎれば足さず、中身を今の所に並べる。
    fn open(&mut self, kind: Kind, line: usize) -> usize {
        // 項目と、表の段と欄は、入れる並びや表と必ず組にする
        let is_part = matches!(kind, Kind::Item { .. } | Kind::Row { .. } | Kind::Cell { .. });
        if self.code.is_some() || self.levels.len() > MAX_DEPTH && !is_part {
            return 0;
        }
        let mut level = Level::new(kind, line);
        if !is_part {
            level.ids = std::mem::take(&mut self.ids);
        }
        self.levels.push(level);
        1
    }

    fn open_item(&mut self, line: usize) -> usize {
        let is_in_list = matches!(self.levels.last(), Some(Level { kind: Kind::List { .. }, .. }));
        // 並びの外の項目も、印を付けて見せる
        let list = if is_in_list { 0 } else { self.open(list_from(None), line) };
        if is_in_list || list > 0 { list + self.open(Kind::Item { check: None }, line) } else { 0 }
    }

    fn close(&mut self) {
        self.flush();
        if self.levels.len() < 2 {
            return;
        }
        let Some(Level { kind, line, ids, blocks }) = self.levels.pop() else { return };
        self.ids.splice(0..0, ids);
        match kind {
            Kind::Root => {}
            Kind::Quote if blocks.is_empty() => {}
            Kind::Quote => self.place(line, Content::Quote(blocks)),
            Kind::List { items, .. } if items.is_empty() => {}
            Kind::List { first, is_loose, items } => {
                self.place(line, Content::List { first, is_loose, items });
            }
            Kind::Item { check } => {
                if let Some(Kind::List { items, .. }) = self.levels.last_mut().map(|l| &mut l.kind) {
                    items.push(Item { line, check, blocks });
                }
            }
            Kind::Cell { is_head, align, across, down } => {
                if let Some(Kind::Row { align: outer, cells }) = self.levels.last_mut().map(|l| &mut l.kind) {
                    cells.push(Cell { blocks, is_head, align: align.or(*outer), across, down });
                }
            }
            Kind::Row { cells, .. } => {
                if let Some(Kind::Table { rows }) = self.levels.last_mut().map(|l| &mut l.kind)
                    && !cells.is_empty()
                {
                    rows.push(Row { line, cells });
                }
            }
            Kind::Table { rows } => {
                blocks.into_iter().for_each(|block| self.add(block));
                match laid_out(rows) {
                    Ok((table, inner)) => {
                        self.ids.extend(inner);
                        self.ids.truncate(MAX_IDS);
                        self.place(line, table);
                    }
                    Err(blocks) if blocks.is_empty() => {}
                    Err(blocks) if self.ids.is_empty() => blocks.into_iter().for_each(|b| self.add(b)),
                    Err(blocks) => self.place(line, Content::Group(blocks)),
                }
            }
        }
    }

    fn start(&mut self, tag: Tag<'a>, at: usize, is_foreign: bool) {
        if !is_foreign && let Some(drawing) = self.stack.find("svg", Reach::Block) {
            self.close_to(drawing);
        }
        let role = Role::of(&tag.name);
        self.make_room(role);
        let is_hidden = self.stack.is_hidden()
            || role == Role::Hidden
            || role != Role::Page && tag.has("hidden")
            || tag.name == "dialog" && !tag.has("open");
        let is_empty = tag.is_empty
            || matches!(role, Role::Break | Role::Rule | Role::Image | Role::Input | Role::Void | Role::Page);
        if is_hidden {
            if !is_empty {
                self.stack.push(tag.name, role, true, 0);
            }
            return;
        }
        let line = self.line_of(at);
        if role.is_block() {
            self.flush();
        }
        let id = tag.get("id").or_else(|| (role == Role::Link).then(|| tag.get("name"))?);
        if let Some(id) = id.filter(|id| !id.is_empty() && self.ids.len() < MAX_IDS) {
            self.ids.push(id);
        }
        // 表の外に書いた部品は、段落を分けるだけ
        if role.is_table_part() && !self.is_in_table() {
            return;
        }
        let levels = self.begin(&tag, role, line);
        if !is_empty && !matches!(role, Role::Lasting(_) | Role::Link) {
            self.stack.push(tag.name, role, false, levels);
        }
    }

    /// 閉じるタグを省ける要素を閉じる。
    fn make_room(&mut self, role: Role) {
        if role.ends_paragraph() {
            self.close_from("p", Reach::Paragraph);
        }
        match role {
            Role::Heading(_) if self.stack.top_is(&[HEADING]) => self.close_from(HEADING, Reach::Block),
            Role::Item => self.close_from("li", Reach::NextItem),
            Role::Term | Role::Description => {
                self.close_from("dt", Reach::NextItem);
                self.close_from("dd", Reach::NextItem);
            }
            Role::Reading => self.close_from("rt", Reach::Inline),
            Role::Word => self.close_from("option", Reach::Inline),
            Role::Section | Role::Caption => self.clear_table(&["table"]),
            Role::Row => self.clear_table(&["table", SECTION]),
            Role::Cell { .. } => {
                self.clear_table(&["table", SECTION, "tr"]);
                if self.stack.top_is(&["table", SECTION]) && !self.stack.is_hidden() {
                    let line = self.counted.1;
                    self.flush();
                    let levels = self.open_row(None, line);
                    self.stack.push("tr".into(), Role::Row, false, levels);
                }
            }
            _ => {}
        }
    }

    /// 今の表の、`keys` のどれかが見えるまで閉じる。
    fn clear_table(&mut self, keys: &[&str]) {
        if self.is_in_table() {
            while !self.stack.top_is(keys) {
                self.pop();
            }
        }
    }

    fn is_in_table(&self) -> bool {
        self.stack.find("table", Reach::Table).is_some()
    }

    fn open_row(&mut self, align: Option<Align>, line: usize) -> usize {
        let is_in_table = matches!(self.levels.last(), Some(Level { kind: Kind::Table { .. }, .. }));
        if is_in_table { self.open(Kind::Row { align, cells: Vec::new() }, line) } else { 0 }
    }

    /// 見せ方を始める。返すのは、足した段の数。
    fn begin(&mut self, tag: &Tag<'_>, role: Role, line: usize) -> usize {
        match role {
            Role::Face(face) => self.hold(face, true),
            Role::Lasting(i) => self.look.lasting[i] += 1,
            Role::Link => {
                let to = tag.get("href").map(|to| Rc::from(to.trim())).filter(|to: &Rc<str>| !to.is_empty());
                self.set_link(to);
            }
            Role::Word => self.space(),
            Role::Mark => self.say("“", line),
            Role::Reading => self.say("(", line),
            Role::Summary => self.hold(Face::Strong, true),
            Role::Paragraph => {
                self.begun = Some(line);
                // 間を空けて並べる項目は、段落の印を付けて書かれる
                if let [.., list, Level { kind: Kind::Item { .. }, .. }] = &mut self.levels[..]
                    && let Kind::List { is_loose, .. } = &mut list.kind
                {
                    *is_loose = true;
                }
            }
            Role::Heading(level) => {
                self.begun = Some(line);
                self.headings.push(level);
            }
            Role::Quote => return self.open(Kind::Quote, line),
            Role::List { is_ordered } => {
                let start = tag.get("start").and_then(|n| n.trim().parse().ok());
                return self.open(list_from(is_ordered.then(|| start.unwrap_or(1))), line);
            }
            Role::Item => return self.open_item(line),
            Role::Term => {
                let levels = self.open_item(line);
                self.hold(Face::Strong, true);
                return levels;
            }
            Role::Code if self.code.is_none() => {
                let language = language_of(tag);
                let at = self.stack.len();
                self.code = Some(Raw { line, at, language, text: String::new(), is_fresh: true });
            }
            Role::Table => return self.open(Kind::Table { rows: Vec::new() }, line),
            Role::Row => return self.open_row(align_of(tag), line),
            Role::Cell { is_head } => return self.open_cell(tag, is_head, line),
            Role::Break => self.break_line(),
            Role::Rule if self.code.is_none() => self.place(line, Content::Rule),
            Role::Image => self.image(tag, line),
            Role::Input => self.input(tag, line),
            _ => {}
        }
        // `<pre><code class="language-…">`
        if let Some(code) = &mut self.code
            && code.language.is_empty()
        {
            code.language = language_of(tag);
        }
        0
    }

    fn open_cell(&mut self, tag: &Tag<'_>, is_head: bool, line: usize) -> usize {
        self.outer_looks.push(self.look.clone());
        let [.., table, Level { kind: Kind::Row { .. }, .. }] = &self.levels[..] else { return 0 };
        // 最初の段は、見せる側が見出しにする
        if is_head && matches!(&table.kind, Kind::Table { rows } if !rows.is_empty()) {
            self.hold(Face::Strong, true);
        }
        let count = |name| tag.get(name).and_then(|n| n.trim().parse().ok());
        let across = count("colspan").unwrap_or(1).max(1);
        // 0 は、表の終わりまで
        let down = count("rowspan").map_or(1, |n: usize| if n == 0 { usize::MAX } else { n });
        self.open(Kind::Cell { is_head, align: align_of(tag), across, down }, line)
    }

    fn break_line(&mut self) {
        match &mut self.code {
            Some(code) => code.text.push('\n'),
            None => self.phrase.iter_mut().for_each(Phrase::break_line),
        }
    }

    fn image(&mut self, tag: &Tag<'_>, line: usize) {
        let label = tag.get("alt").unwrap_or_default();
        let source = tag.get("src").map(|source| source.trim().to_owned()).filter(|s| !s.is_empty());
        match source {
            Some(source) if self.code.is_none() => self.decorated(line).image(source, &label),
            _ if !label.trim().is_empty() => self.say(&label, line),
            _ => {}
        }
    }

    fn input(&mut self, tag: &Tag<'_>, line: usize) {
        match tag.get("type").unwrap_or_default().to_ascii_lowercase().as_str() {
            "checkbox" => {
                let is_checked = tag.has("checked");
                if let Some(Level { kind: Kind::Item { check }, blocks, .. }) = self.levels.last_mut()
                    && check.is_none()
                    && blocks.is_empty()
                    && self.phrase.is_none()
                    && self.code.is_none()
                {
                    *check = Some(is_checked);
                } else {
                    self.say(if is_checked { "☑ " } else { "☐ " }, line);
                }
            }
            "submit" | "button" | "reset" => {
                let label = tag.get("value").unwrap_or_default();
                if !label.trim().is_empty() {
                    self.say(&format!(" {label} "), line);
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, name: Cow<'a, str>) {
        let role = Role::of(&name);
        let reach = match role {
            Role::Paragraph => Reach::Paragraph,
            Role::Item => Reach::Item,
            Role::Table => Reach::Table,
            role if role.is_table_part() => Reach::Table,
            role if role.is_block() || role == Role::Hidden || name == "button" => Reach::Block,
            _ => Reach::Inline,
        };
        if let Some(at) = self.stack.find(&role.key(name), reach) {
            self.close_to(at);
        } else if !self.stack.is_hidden() {
            match role {
                Role::Lasting(i) => {
                    self.look.lasting[i] = self.look.lasting[i].saturating_sub(1);
                    self.undecorate();
                }
                Role::Link => self.set_link(None),
                // `</br>` も `<br>` として読まれる
                Role::Break => self.break_line(),
                Role::Paragraph => self.flush(),
                _ => {}
            }
        }
    }

    fn close_from(&mut self, key: &str, reach: Reach) {
        if let Some(at) = self.stack.find(key, reach) {
            self.close_to(at);
        }
    }

    /// `at` にある要素までを閉じる。
    fn close_to(&mut self, at: usize) {
        while self.stack.len() > at {
            self.pop();
        }
    }

    fn pop(&mut self) {
        let Some(element) = self.stack.pop() else { return };
        if element.is_hidden {
            return;
        }
        let role = element.role;
        if role.is_block() {
            self.flush();
        }
        match role {
            Role::Face(face) => self.hold(face, false),
            Role::Summary | Role::Term => self.hold(Face::Strong, false),
            Role::Word => self.space(),
            Role::Mark => self.say("”", self.counted.1),
            Role::Reading => self.say(")", self.counted.1),
            Role::Heading(_) => _ = self.headings.pop(),
            Role::Code => self.end_code(),
            _ => {}
        }
        for _ in 0..element.levels {
            self.close();
        }
        if let Role::Cell { .. } = role
            && let Some(outer) = self.outer_looks.pop()
        {
            self.look = outer;
        }
    }

    fn end_code(&mut self) {
        let Some(Raw { line, language, mut text, .. }) = self.code.take_if(|c| c.at == self.stack.len())
        else {
            return;
        };
        if text.ends_with('\n') {
            text.pop();
        }
        if !text.trim().is_empty() {
            self.place(line, Content::Code { language, text, spans: Vec::new() });
        }
    }

    fn finish(mut self) -> Document {
        self.close_to(0);
        self.flush();
        let mut blocks = self.levels.pop().map(|root| root.blocks).unwrap_or_default();
        // 終わりに置いた目印は、最後のかたまりを指す
        if let Some(last) = blocks.last_mut().filter(|last| last.id.is_none()) {
            last.id = self.ids.pop();
        }
        Document { blocks }
    }
}

fn list_from(first: Option<u64>) -> Kind {
    Kind::List { first, is_loose: false, items: Vec::new() }
}

fn align_of(tag: &Tag<'_>) -> Option<Align> {
    match tag.get("align")?.trim().to_ascii_lowercase().as_str() {
        "left" => Some(Align::Left),
        "center" | "middle" => Some(Align::Center),
        "right" => Some(Align::Right),
        _ => None,
    }
}

/// `class` に書いた、コードの言語。
fn language_of(tag: &Tag<'_>) -> String {
    let class = tag.get("class").unwrap_or_default();
    let named = |c: &str| c.strip_prefix("language-").or(c.strip_prefix("lang-")).map(str::to_owned);
    // mermaid は、`<pre class="mermaid">` と書いて使う
    let mut classes = class.split_whitespace();
    classes.find_map(|c| named(c).or((c == "mermaid").then(|| c.to_owned()))).unwrap_or_default()
}
