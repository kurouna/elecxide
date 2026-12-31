//! タグと文字の並びを読み、要素を開いて閉じる。

use std::borrow::Cow;
use std::rc::Rc;

use document::{Align, Content};
use style::Face;

use crate::Part;
use crate::element::{HEADING, Role, SECTION};
use crate::lines::Lines;
use crate::phrase::is_space;
use crate::space::{Space, ends_drawing};
use crate::stack::{Held, Reach, Stack};
use crate::table::Cell;
use crate::token::{Tag, Token, Tokens};
use crate::tree::Tree;
use crate::words::Words;

/// `line` は最初の行の番号。`is_lenient` なら、閉じない `<` を文字として残す。
pub fn read(source: &str, line: usize, is_lenient: bool) -> Part {
    // 書き出した道具が残した印は、文字ではない
    let source = source.trim_start_matches('\u{feff}');
    let mut reader = Reader {
        lines: Lines::new(source, line),
        stack: Stack::default(),
        words: Words::new(source.len()),
        tree: Tree::new(),
    };
    let mut tokens = Tokens::new(source);
    while let Some((at, token)) = tokens.read(reader.stack.space()) {
        reader.lines.go_to(at);
        match token {
            Token::Text(text) => reader.text(&text),
            Token::Start(tag) => reader.start(tag),
            Token::End(name) => reader.end(name),
            Token::Unfinished(text) if is_lenient => reader.text(text),
            Token::Raw(_) | Token::Unfinished(_) => {}
        }
    }
    reader.close_to(0);
    reader.flush();
    debug_assert!(reader.words.is_closed(), "要素の変えたものは、閉じるときに戻す");
    reader.tree.finish()
}

struct Reader<'a> {
    lines: Lines<'a>,
    stack: Stack<'a>,
    words: Words,
    tree: Tree,
}

impl<'a> Reader<'a> {
    fn text(&mut self, text: &str) {
        if !self.stack.is_hidden() {
            // 段落の行は、最初の文字のある行
            self.lines.skip(is_space);
            self.words.text(text, self.lines.now());
        }
    }

    /// 途中の文字を、段落か見出しとして置く。
    fn flush(&mut self) {
        if let Some((line, content)) = self.words.end_paragraph() {
            self.tree.place(line, content);
        }
    }

    // --- 始まりのタグ ---

    fn start(&mut self, tag: Tag<'a>) {
        if ends_drawing(&tag) {
            self.leave_drawing();
        }
        let space = self.stack.space().of_child(&tag);
        let role = Role::of(&tag.name, space);
        self.make_room(role);
        let is_hidden = self.stack.is_hidden()
            || role == Role::Hidden
            || role != Role::Page && tag.has("hidden")
            || tag.name == "dialog" && !tag.has("open");
        // HTML の要素の `/>` は、何も閉じない
        let is_closed = tag.has_slash && space != Space::Html;
        if is_hidden {
            if !role.is_void() && !is_closed {
                self.stack.hide(tag.name, role, space);
            }
            return;
        }
        if role.is_block() {
            self.flush();
        }
        self.name(&tag, role);
        // `<pre><code class="language-…">`
        self.words.name_code(|| language_of(&tag));
        match role {
            // 表の外に書いた部品は、段落を分けるだけ
            role if role.is_table_part() && !self.is_in_table() => {}
            role if role.is_void() => self.put(&tag, role),
            Role::Lasting(i) => self.words.last(i, true),
            Role::Link => {
                let to = tag.get("href").map(|to| Rc::from(to.trim())).filter(|to: &Rc<str>| !to.is_empty());
                self.words.link(to);
            }
            _ => {
                let held = self.begin(&tag, role);
                self.stack.push(tag.name, role, space, held);
                if is_closed {
                    self.pop();
                }
            }
        }
    }

    /// 文書の中のリンクが指す名前。
    fn name(&mut self, tag: &Tag<'_>, role: Role) {
        let id = tag.get("id").filter(|id| !id.is_empty());
        let name = tag
            .get("name")
            .filter(|name| role == Role::Link && !name.is_empty() && id.as_ref() != Some(name));
        id.into_iter().chain(name).for_each(|name| self.tree.name(name));
    }

    /// 図か数式の中なら、その外か、中に埋めた HTML まで戻る。
    fn leave_drawing(&mut self) {
        while !self.stack.space().holds_html() {
            self.pop();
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
                    self.flush();
                    let levels = self.tree.open_row(None, self.lines.now());
                    let held = Held { levels, ..Held::default() };
                    self.stack.push("tr".into(), Role::Row, Space::Html, held);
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

    /// 見せ方を始める。変えたものは、閉じるときに `pop` が戻す。
    fn begin(&mut self, tag: &Tag<'_>, role: Role) -> Held {
        let line = self.lines.now();
        let mut held = Held::default();
        match role {
            Role::Face(face) => self.words.hold(face, true),
            Role::Word => self.words.space(),
            Role::Mark => self.words.say("“", line),
            Role::Reading => self.words.say("(", line),
            Role::Script(mark) => self.words.say(mark, line),
            Role::Summary => self.words.hold(Face::Strong, true),
            Role::Paragraph => {
                self.words.begin_paragraph(line);
                // 間を空けて並べる項目は、段落の印を付けて書かれる
                self.tree.loosen();
            }
            Role::Heading(level) => self.words.begin_heading(level, line),
            Role::Section => self.tree.divide_table(),
            Role::Cell { is_head } => {
                held.look = Some(Box::new(self.words.look()));
                // 最初の段は、見せる側が見出しにする
                if is_head && self.tree.has_rows() {
                    self.words.hold(Face::Strong, true);
                }
            }
            Role::Term => self.words.hold(Face::Strong, true),
            Role::Code => {
                held.is_code = self.words.begin_code(line);
                self.words.name_code(|| language_of(tag));
            }
            _ => {}
        }
        // 書かれたとおりに見せる間は、組まない
        if !self.words.is_code() {
            held.levels = self.open_level(tag, role, line);
        }
        held
    }

    /// 木の段を足す。返すのは、足した数。
    fn open_level(&mut self, tag: &Tag<'_>, role: Role, line: usize) -> usize {
        match role {
            Role::Quote => self.tree.open_quote(line),
            Role::List { is_ordered } => {
                let start = tag.get("start").and_then(|n| n.trim().parse().ok());
                self.tree.open_list(is_ordered.then(|| start.unwrap_or(1)), line)
            }
            Role::Item | Role::Term => self.tree.open_item(line),
            Role::Table => self.tree.open_table(line),
            Role::Row => self.tree.open_row(align_of(tag), line),
            Role::Cell { is_head } => {
                let count = |name| tag.get(name).and_then(|n| n.trim().parse().ok());
                let across = count("colspan").unwrap_or(1).max(1);
                // 0 は、同じ `thead` か `tbody` の終わりまで
                let down = count("rowspan").map_or(1, |n: usize| if n == 0 { usize::MAX } else { n });
                let cell = Cell { blocks: Vec::new(), is_head, align: align_of(tag), across, down };
                self.tree.open_cell(cell, line)
            }
            _ => 0,
        }
    }

    /// 中身を持たないものを置く。
    fn put(&mut self, tag: &Tag<'_>, role: Role) {
        let line = self.lines.now();
        match role {
            Role::Break => self.words.break_line(),
            Role::Rule if !self.words.is_code() => self.tree.place(line, Content::Rule),
            Role::Image => self.words.image(tag.source(), &tag.get("alt").unwrap_or_default(), line),
            Role::Input => self.input(tag, line),
            _ => {}
        }
    }

    fn input(&mut self, tag: &Tag<'_>, line: usize) {
        match tag.get("type").unwrap_or_default().to_ascii_lowercase().as_str() {
            "checkbox" => {
                let is_checked = tag.has("checked");
                if !self.words.is_empty() || !self.tree.check_item(is_checked) {
                    self.words.say(if is_checked { "☑ " } else { "☐ " }, line);
                }
            }
            "submit" | "button" | "reset" => {
                let label = tag.get("value").unwrap_or_default();
                if !label.trim().is_empty() {
                    self.words.say(&format!(" {label} "), line);
                }
            }
            _ => {}
        }
    }

    // --- 終わりのタグ ---

    fn end(&mut self, name: Cow<'a, str>) {
        if let Some(at) = self.foreign(&name) {
            return self.close_to(at);
        }
        let role = Role::of(&name, Space::Html);
        let is_open = match role {
            Role::Lasting(i) => self.words.is_lasting(i),
            Role::Link => self.words.is_in_link(),
            Role::Paragraph | Role::Break => true,
            _ => false,
        };
        // 図や数式の外で始まったものが終われば、図も数式も終わる
        if is_open {
            self.leave_drawing();
        }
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
                Role::Lasting(i) => self.words.last(i, false),
                Role::Link => self.words.link(None),
                // `</br>` も `<br>` として読まれる
                Role::Break => self.words.break_line(),
                Role::Paragraph => self.flush(),
                _ => {}
            }
        }
    }

    /// 閉じる相手の、図か数式の要素。
    fn foreign(&self, name: &str) -> Option<usize> {
        match (name, self.stack.space()) {
            // ブラウザは、中に閉じ忘れがあると図を閉じない。それでは、後ろの本文まで見えなくなる
            ("svg", _) => self.stack.find(name, Reach::Drawing),
            (_, Space::Html) => None,
            _ => self.stack.find(name, Reach::Foreign),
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

    /// いちばん内側の要素を閉じ、`begin` の変えたものを戻す。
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
            Role::Face(face) => self.words.hold(face, false),
            Role::Summary | Role::Term => self.words.hold(Face::Strong, false),
            Role::Word => self.words.space(),
            Role::Mark => self.words.say("”", self.lines.now()),
            Role::Reading => self.words.say(")", self.lines.now()),
            Role::Heading(_) => self.words.end_heading(),
            _ => {}
        }
        let Held { levels, look, is_code } = element.held;
        if is_code && let Some((line, content)) = self.words.end_code() {
            self.tree.place(line, content);
        }
        for _ in 0..levels {
            self.flush();
            self.tree.close();
        }
        if role == Role::Section {
            self.tree.divide_table();
        }
        look.into_iter().for_each(|look| self.words.restore(*look));
    }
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
