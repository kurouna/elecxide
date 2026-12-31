//! 読む部品の出す並びを、`Document` の木に組み直す。

use std::collections::HashMap;
use std::ops::Range;

use constants::preview::MAX_DEPTH;
use document::{Align, Block, Content, Document, Item, Rich, TableRow};
use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use style::Face;

use crate::inline::Inline;
use crate::slug::Slugs;

const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_FOOTNOTES)
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_GFM)
    .union(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);

pub fn read(source: &str) -> Document {
    let mut reader = Reader {
        starts: std::iter::once(0).chain(source.match_indices('\n').map(|(at, _)| at + 1)).collect(),
        levels: vec![Level::new(Kind::Root, 0)],
        too_deep: 0,
        inline: None,
        code: None,
        slugs: Slugs::default(),
        notes: Notes::default(),
        ids: Vec::new(),
    };
    for (event, at) in Parser::new_ext(source, OPTIONS).into_offset_iter() {
        reader.take(event, &at);
    }
    reader.finish()
}

/// 中にほかの段落を持つもの。
enum Kind {
    Root,
    Quote,
    List { first: Option<u64>, is_loose: bool, items: Vec<Item> },
    Item { check: Option<bool> },
    Table { columns: Vec<Align>, rows: Vec<TableRow> },
    Row { cells: Vec<Rich> },
    Note { label: String },
}

/// 開いているもの。
struct Level {
    kind: Kind,
    line: usize,
    blocks: Vec<Block>,
}

impl Level {
    fn new(kind: Kind, line: usize) -> Self {
        Self { kind, line, blocks: Vec::new() }
    }
}

/// 脚注。番号は、文の中で指した順。
#[derive(Default)]
struct Notes {
    numbers: HashMap<String, usize>,
    /// 本文の無い指し方もあるので、番号は終わりに付ける。
    bodies: Vec<(String, Item)>,
}

impl Notes {
    fn number(&mut self, label: &str) -> usize {
        let next = self.numbers.len() + 1;
        *self.numbers.entry(label.to_owned()).or_insert(next)
    }
}

fn note_id(label: &str) -> String {
    format!("footnote-{label}")
}

/// 文字をそのまま集めているもの。
struct Raw {
    line: usize,
    text: String,
    /// コードなら、その言語。`None` は HTML。
    language: Option<String>,
}

struct Reader {
    /// 行の頭のバイト位置。
    starts: Vec<usize>,
    /// 外側から順。空にはならない。
    levels: Vec<Level>,
    /// 深すぎて数えるだけにした、開いているものの数。
    too_deep: usize,
    inline: Option<Inline>,
    code: Option<Raw>,
    slugs: Slugs,
    notes: Notes,
    /// まだ付ける相手の無い目印。
    ids: Vec<String>,
}

impl Reader {
    fn line_of(&self, at: usize) -> usize {
        self.starts.partition_point(|start| *start <= at) - 1
    }

    fn take(&mut self, event: Event<'_>, at: &Range<usize>) {
        let line = self.line_of(at.start);
        match event {
            Event::Start(tag) => self.start(tag, line),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => match &mut self.code {
                Some(raw) => raw.text.push_str(&text),
                None => self.inline(line).text(&text),
            },
            Event::Html(html) => match &mut self.code {
                Some(raw) => raw.text.push_str(&html),
                None => self.inline(line).html(&html),
            },
            Event::InlineHtml(html) => self.inline(line).html(&html),
            Event::Code(code) => self.inline(line).code(&code),
            Event::SoftBreak => self.inline(line).soft_break(),
            Event::HardBreak => self.inline(line).hard_break(),
            Event::Rule => self.push(line, Content::Rule),
            Event::TaskListMarker(done) => {
                if let Some(Kind::Item { check }) = self.levels.last_mut().map(|l| &mut l.kind) {
                    *check = Some(done);
                }
            }
            Event::FootnoteReference(label) => {
                let number = self.notes.number(&label);
                self.inline(line).link(&format!("[{number}]"), format!("#{}", note_id(&label)));
            }
            // 数式は、読む設定にしていない
            Event::InlineMath(text) | Event::DisplayMath(text) => self.inline(line).code(&text),
        }
    }

    /// 書いている途中の文字。段落の印の無い、詰めた並びの項目なら、ここで始める。
    fn inline(&mut self, line: usize) -> &mut Inline {
        self.inline.get_or_insert_with(|| Inline::new(line))
    }

    /// 途中の文字を、段落として置く。
    fn flush(&mut self) {
        if let Some(mut inline) = self.inline.take() {
            let line = inline.line();
            self.ids.extend(inline.take_ids());
            inline.contents().into_iter().for_each(|content| self.add(Block::new(line, content)));
        }
    }

    fn push(&mut self, line: usize, content: Content) {
        self.flush();
        self.add(Block::new(line, content));
    }

    fn add(&mut self, mut block: Block) {
        block.ids.append(&mut self.ids);
        if let Some(level) = self.levels.last_mut() {
            level.blocks.push(block);
        }
    }

    fn open(&mut self, kind: Kind, line: usize) {
        self.flush();
        // 数の上限が無いと、`>` を並べただけの文書で、木をたどる側が溢れる
        // 項目と段は、入れる並びや表と必ず組にする
        let is_part = matches!(kind, Kind::Item { .. } | Kind::Row { .. });
        if self.too_deep > 0 || self.levels.len() > MAX_DEPTH && !is_part {
            self.too_deep += 1;
        } else {
            self.levels.push(Level::new(kind, line));
        }
    }

    /// いちばん内側のものを閉じて取り出す。数えただけのものなら `None`。
    fn close(&mut self) -> Option<Level> {
        self.flush();
        if self.too_deep > 0 {
            self.too_deep -= 1;
            return None;
        }
        (self.levels.len() > 1).then(|| self.levels.pop())?
    }

    fn start(&mut self, tag: Tag<'_>, line: usize) {
        match tag {
            Tag::Paragraph => {
                self.flush();
                // 段落の印が付くのは、項目の間を空けた並びだけ
                if let [.., list, item] = &mut self.levels[..]
                    && matches!(item.kind, Kind::Item { .. })
                    && let Kind::List { is_loose, .. } = &mut list.kind
                {
                    *is_loose = true;
                }
                self.inline = Some(Inline::new(line));
            }
            Tag::Heading { .. } => {
                self.flush();
                self.inline = Some(Inline::new(line));
            }
            Tag::BlockQuote(kind) => {
                self.open(Kind::Quote, line);
                if let Some(kind) = kind {
                    self.add(Block::new(line, Content::Paragraph(alert(kind))));
                }
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let language = match kind {
                    CodeBlockKind::Indented => String::new(),
                    CodeBlockKind::Fenced(info) => first_word(&info),
                };
                self.code = Some(Raw { line, text: String::new(), language: Some(language) });
            }
            Tag::MetadataBlock(_) => {
                self.flush();
                self.code = Some(Raw { line, text: String::new(), language: Some("yaml".into()) });
            }
            Tag::HtmlBlock => {
                self.flush();
                self.code = Some(Raw { line, text: String::new(), language: None });
            }
            Tag::List(first) => self.open(Kind::List { first, is_loose: false, items: Vec::new() }, line),
            Tag::Item => self.open(Kind::Item { check: None }, line),
            Tag::FootnoteDefinition(label) => self.open(Kind::Note { label: label.into_string() }, line),
            Tag::Table(aligns) => {
                let columns = aligns.into_iter().map(align).collect();
                self.open(Kind::Table { columns, rows: Vec::new() }, line);
            }
            Tag::TableHead | Tag::TableRow => self.open(Kind::Row { cells: Vec::new() }, line),
            Tag::TableCell => self.inline = Some(Inline::new(line)),
            Tag::Emphasis => self.inline(line).begin(Face::Emphasis),
            Tag::Strong => self.inline(line).begin(Face::Strong),
            Tag::Strikethrough => self.inline(line).begin(Face::Strike),
            Tag::Link { dest_url, .. } => self.inline(line).begin_link(dest_url.into_string()),
            Tag::Image { dest_url, .. } => self.inline(line).begin_image(dest_url.into_string()),
            // 読む設定にしていないもの
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.flush(),
            TagEnd::Heading(level) => {
                let Some(mut inline) = self.inline.take() else { return };
                let line = inline.line();
                self.ids.extend(inline.take_ids());
                let (name, text) = inline.heading();
                let id = self.slugs.next(&name);
                let content = Content::Heading { level: level as usize, text };
                self.add(Block { line, ids: id.into_iter().collect(), content });
            }
            TagEnd::CodeBlock | TagEnd::MetadataBlock(_) | TagEnd::HtmlBlock => {
                let Some(Raw { line, mut text, language }) = self.code.take() else { return };
                match language {
                    Some(language) => {
                        // 終わりの改行は、囲みの前のもの
                        if text.ends_with('\n') {
                            text.pop();
                        }
                        self.add(Block::new(line, Content::Code { language, text, spans: Vec::new() }));
                    }
                    None => self.html(line, &text),
                }
            }
            TagEnd::TableCell => {
                let mut inline = self.inline.take();
                self.ids.extend(inline.iter_mut().flat_map(Inline::take_ids));
                let cell = inline.map(Inline::rich).unwrap_or_default();
                if let Some(Kind::Row { cells }) = self.levels.last_mut().map(|l| &mut l.kind) {
                    cells.push(cell);
                }
            }
            TagEnd::BlockQuote(_)
            | TagEnd::List(_)
            | TagEnd::Item
            | TagEnd::FootnoteDefinition
            | TagEnd::Table
            | TagEnd::TableHead
            | TagEnd::TableRow => {
                if let Some(level) = self.close() {
                    self.closed(level);
                }
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image => {
                self.inline.iter_mut().for_each(Inline::end);
            }
            _ => {}
        }
    }

    fn closed(&mut self, level: Level) {
        let Level { kind, line, blocks } = level;
        let content = match kind {
            Kind::Root => return,
            Kind::Quote => Content::Quote(blocks),
            Kind::List { first, is_loose, items } => Content::List { first, is_loose, items },
            Kind::Table { columns, rows } => Content::Table { columns, rows },
            Kind::Item { check } => {
                let item = Item { line, check, blocks };
                match self.levels.last_mut().map(|l| &mut l.kind) {
                    Some(Kind::List { items, .. }) => items.push(item),
                    _ => item.blocks.into_iter().for_each(|block| self.add(block)),
                }
                return;
            }
            Kind::Row { cells } => {
                if let Some(Kind::Table { rows, .. }) = self.levels.last_mut().map(|l| &mut l.kind) {
                    rows.push(TableRow { line, cells });
                }
                return;
            }
            Kind::Note { label } => {
                let mut blocks = blocks;
                if let Some(first) = blocks.first_mut() {
                    first.ids.push(note_id(&label));
                }
                self.notes.bodies.push((label, Item { line, check: None, blocks }));
                return;
            }
        };
        self.add(Block::new(line, content));
    }

    /// HTML のかたまり。
    fn html(&mut self, line: usize, html: &str) {
        let html::Part { blocks, ids } = html::parse_part(html, line);
        let mut part = Document { blocks };
        // 見出しは、Markdown のものと同じように目次から指せる
        part.each_block(&mut |block| {
            if let Content::Heading { text, .. } = &block.content {
                block.ids.extend(self.slugs.next(&text.text));
            }
        });
        part.blocks.into_iter().for_each(|block| self.add(block));
        self.ids.extend(ids);
    }

    fn finish(mut self) -> Document {
        while let Some(level) = self.close() {
            self.closed(level);
        }
        let mut blocks = self.levels.pop().map(|root| root.blocks).unwrap_or_default();
        if let Some(last) = blocks.last_mut() {
            last.ids.append(&mut self.ids);
        }
        let bodies = std::mem::take(&mut self.notes.bodies);
        let mut notes: Vec<_> =
            bodies.into_iter().map(|(label, item)| (self.notes.number(&label), item)).collect();
        if let Some((_, first)) = notes.first() {
            let line = first.line;
            blocks.push(Block::new(line, Content::Rule));
            notes.sort_by_key(|(number, _)| *number);
            // 本文の無い脚注があると番号が飛ぶので、項目の数え方には任せない
            for (number, item) in notes {
                let line = item.line;
                let list = Content::List { first: Some(number as u64), is_loose: false, items: vec![item] };
                blocks.push(Block::new(line, list));
            }
        }
        Document { blocks }
    }
}

fn first_word(info: &str) -> String {
    info.split(|c: char| c.is_whitespace() || [',', '{'].contains(&c)).next().unwrap_or_default().to_owned()
}

fn align(alignment: Alignment) -> Align {
    match alignment {
        Alignment::None | Alignment::Left => Align::Left,
        Alignment::Center => Align::Center,
        Alignment::Right => Align::Right,
    }
}

/// GitHub の注意書きの題。
fn alert(kind: BlockQuoteKind) -> Rich {
    let (name, face) = match kind {
        BlockQuoteKind::Note => ("Note", Face::Function),
        BlockQuoteKind::Tip => ("Tip", Face::Added),
        BlockQuoteKind::Important => ("Important", Face::Keyword),
        BlockQuoteKind::Warning => ("Warning", Face::Modified),
        BlockQuoteKind::Caution => ("Caution", Face::Removed),
    };
    let whole = 0..name.len();
    Rich { spans: vec![(whole.clone(), face), (whole, Face::Strong)], ..Rich::plain(name) }
}
