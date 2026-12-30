//! 文書の木を、行の並びにする。

use std::ops::Range;

use constants::preview::{HEADING_SIZES, ITEM_MARKS, MARK_COLUMNS, QUOTE_COLUMNS, UNDERLINED_LEVELS};
use style::Face;

use crate::{
    Align, Block, Code, Column, Content, Document, Item, LineKind, LineLook, Rich, Sheet, Table, TableRow,
};

/// 行の頭から数えないので、タブは 1 桁と見なす。
fn width(text: &str) -> usize {
    text::display_width(text, 1)
}

pub fn typeset(document: &Document) -> Sheet {
    let mut setter = Setter::default();
    setter.blocks(&document.blocks, true);
    let mut sheet = setter.sheet;
    if sheet.form.looks.is_empty() {
        sheet.form.looks.push(LineLook::default());
    }
    // 入れ子のものは外のものより先に加わることがあるので、始まりの順に直す
    sheet.form.links.sort_by_key(|(at, _)| at.start);
    sheet
}

/// 今いる所の左の縁。
#[derive(Clone, Debug, Default)]
struct Edge {
    indent: usize,
    bars: Vec<usize>,
    /// 並びの中の深さ。
    depth: usize,
    /// 次の行の頭に置く印。
    mark: Option<(String, Option<Face>)>,
}

#[derive(Default)]
struct Setter {
    sheet: Sheet,
    edge: Edge,
}

impl Setter {
    fn blocks(&mut self, blocks: &[Block], is_loose: bool) {
        for (i, block) in blocks.iter().enumerate() {
            if i > 0 && is_loose {
                self.blank();
            }
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block) {
        self.came_from(block.line);
        self.sheet.form.anchors.extend(block.id.clone().map(|id| (id, self.sheet.form.looks.len())));
        match &block.content {
            Content::Heading { level, text } => {
                let size = HEADING_SIZES[level.saturating_sub(1).min(HEADING_SIZES.len() - 1)];
                let look = LineLook { size, is_underlined: *level <= UNDERLINED_LEVELS, ..self.look() };
                self.rich(text, &look, Some(Face::Heading));
            }
            Content::Paragraph(text) | Content::Figure { text, .. } => {
                let look = self.look();
                self.rich(text, &look, None);
            }
            Content::Code { language, text, spans } => self.code(language, text, spans),
            Content::Quote(blocks) => {
                let outer = self.edge.clone();
                self.flush_mark();
                let bars = self.edge.bars.iter().copied().chain([self.edge.indent]).collect();
                self.edge = Edge { indent: self.edge.indent + QUOTE_COLUMNS, bars, ..self.edge.clone() };
                self.blocks(blocks, true);
                self.edge = outer.without_mark();
            }
            Content::List { first, is_loose, items } => self.list(*first, *is_loose, items),
            Content::Table { columns, rows } => self.table(columns, rows),
            Content::Picture(picture) => {
                self.flush_mark();
                self.sheet.form.pictures.push((self.sheet.form.looks.len(), picture.clone()));
                let look = self.look();
                self.line(&Rich::default(), look);
            }
            Content::Notice(reason) => {
                let look = self.look();
                self.rich(&Rich::plain(reason.clone()), &look, Some(Face::Notice));
            }
            Content::Group(blocks) => self.blocks(blocks, true),
            Content::Rule => {
                self.flush_mark();
                let look = LineLook { kind: LineKind::Rule, ..self.look() };
                self.line(&Rich::default(), look);
            }
        }
    }

    /// 次の行が、元の本文のどこに当たるか。
    fn came_from(&mut self, source: usize) {
        let line = self.sheet.form.looks.len();
        match self.sheet.form.sources.last_mut() {
            // 同じ行に当たるものが続いたら、外側の始まりを残す
            Some((last, _)) if *last == line => {}
            // 脚注のように元の順と違うものは、並びを乱すので覚えない
            Some((_, before)) if *before > source => {}
            _ => self.sheet.form.sources.push((line, source)),
        }
    }

    fn look(&self) -> LineLook {
        LineLook { indent: self.edge.indent, bars: self.edge.bars.clone(), ..LineLook::default() }
    }

    fn blank(&mut self) {
        let look = self.look();
        self.line(&Rich::default(), look);
    }

    /// 印の横に文字が来ないなら、印だけの行にする。
    fn flush_mark(&mut self) {
        if self.edge.mark.is_some() {
            let look = self.look();
            self.rich(&Rich::default(), &look, None);
        }
    }

    /// 1 行を加える。改行を含まないこと。
    fn line(&mut self, rich: &Rich, look: LineLook) {
        let sheet = &mut self.sheet;
        if !sheet.form.looks.is_empty() {
            sheet.text.push('\n');
        }
        let start = sheet.text.len();
        sheet.text.push_str(&rich.text);
        let shift = |at: &Range<usize>| start + at.start..start + at.end;
        sheet.spans.extend(rich.spans.iter().map(|(at, face)| (shift(at), *face)));
        sheet.form.links.extend(rich.links.iter().map(|(at, to)| (shift(at), to.clone())));
        sheet.form.looks.push(look);
    }

    /// 改行で分けて加える。印があれば、最初の行の頭に置き、続きをその幅だけ下げる。
    fn rich(&mut self, rich: &Rich, look: &LineLook, whole: Option<Face>) {
        self.lines(lines(&rich.text, &rich.spans, &rich.links), look, whole);
    }

    fn lines(&mut self, lines: Vec<Rich>, look: &LineLook, whole: Option<Face>) {
        for (i, mut part) in lines.into_iter().enumerate() {
            if let Some(face) = whole {
                part.spans.insert(0, (0..part.text.len(), face));
            }
            if i > 0 {
                self.line(&part, look.clone());
                continue;
            }
            if let Some((mark, face)) = self.edge.mark.take() {
                let first = LineLook { mark: mark.len(), ..look.clone() };
                let mut marked = Rich { text: mark.clone(), ..Rich::default() };
                marked.spans.extend(face.map(|face| (0..mark.trim_end().len(), face)));
                append(&mut marked, &part);
                self.line(&marked, first);
            } else {
                self.line(&part, look.clone());
            }
        }
    }

    fn code(&mut self, language: &str, text: &str, spans: &[(Range<usize>, Face)]) {
        self.flush_mark();
        let block = self.sheet.form.codes.len();
        let first = self.sheet.form.looks.len();
        let look = LineLook { kind: LineKind::Code(block), ..self.look() };
        self.lines(lines(text, spans, &[]), &look, None);
        let lines = first..self.sheet.form.looks.len();
        self.sheet.form.codes.push(Code { language: language.to_owned(), lines });
    }

    fn list(&mut self, first: Option<u64>, is_loose: bool, items: &[Item]) {
        let outer = self.edge.clone();
        self.flush_mark();
        // 番号の桁が違っても、文字の始まりをそろえる
        let last = first.map(|n| n.saturating_add(items.len() as u64).saturating_sub(1));
        let digits = last.map_or(0, |n| n.to_string().len());
        for (i, item) in items.iter().enumerate() {
            self.edge = outer.clone().without_mark();
            if i > 0 && is_loose {
                self.blank();
            }
            let mark = match (item.check, first) {
                (Some(true), _) => "☑ ".to_owned(),
                (Some(false), _) => "☐ ".to_owned(),
                (None, Some(n)) => format!("{:>digits$}. ", n.saturating_add(i as u64)),
                (None, None) => format!("{} ", ITEM_MARKS[outer.depth.min(ITEM_MARKS.len() - 1)]),
            };
            self.edge = Edge {
                indent: outer.indent + first.map_or(MARK_COLUMNS, |_| width(&mark)),
                bars: outer.bars.clone(),
                depth: outer.depth + 1,
                mark: Some((mark, Some(Face::ListMark))),
            };
            self.came_from(item.line);
            self.blocks(&item.blocks, is_loose);
            // 中身の無い項目も、印は見せる
            self.flush_mark();
        }
        self.edge = outer.without_mark();
    }

    fn table(&mut self, aligns: &[Align], rows: &[TableRow]) {
        self.flush_mark();
        let table = self.sheet.form.tables.len();
        let mut columns: Vec<_> = aligns.iter().map(|align| Column { align: *align, width: 0 }).collect();
        for (i, row) in rows.iter().enumerate() {
            self.came_from(row.line);
            let mut line = Rich::default();
            // 足りない欄は補わない。欄の多い表に短い行が並ぶと、書かれたものの何千倍にもなる
            for (n, (column, cell)) in columns.iter_mut().zip(&row.cells).enumerate() {
                let cell = one_line(cell);
                column.width = column.width.max(width(&cell.text));
                if n > 0 {
                    line.text.push('\t');
                }
                append(&mut line, &cell);
            }
            if i == 0 {
                line.spans.insert(0, (0..line.text.len(), Face::Strong));
            }
            let look = LineLook { kind: LineKind::Row(table), is_underlined: true, ..self.look() };
            self.line(&line, look);
        }
        self.sheet.form.tables.push(Table { columns });
    }
}

impl Edge {
    /// 印は、1 度だけ置く。
    fn without_mark(self) -> Self {
        Self { mark: None, ..self }
    }
}

type Marks<T> = [(Range<usize>, T)];

/// 改行で分ける。飾りは、掛かっている行だけに配る。行ごとに飾りをすべて見ると、長いコードでは掛けた数になる。
fn lines(text: &str, spans: &Marks<Face>, links: &Marks<String>) -> Vec<Rich> {
    let (mut starts, mut lines, mut start) = (Vec::new(), Vec::new(), 0);
    for line in text.split('\n') {
        starts.push(start);
        lines.push(Rich::plain(line));
        start += line.len() + 1;
    }
    deal(spans, &starts, &mut lines, |line| &mut line.spans);
    deal(links, &starts, &mut lines, |line| &mut line.links);
    lines
}

fn deal<T: Clone>(
    marks: &Marks<T>,
    starts: &[usize],
    lines: &mut [Rich],
    of: impl Fn(&mut Rich) -> &mut Vec<(Range<usize>, T)>,
) {
    for (at, value) in marks {
        let first = starts.partition_point(|start| *start <= at.start).saturating_sub(1);
        let after = starts[first..].iter().zip(&mut lines[first..]);
        for (start, line) in after.take_while(|(start, _)| **start < at.end) {
            let (from, to) = (at.start.saturating_sub(*start), (at.end - start).min(line.text.len()));
            if from < to {
                of(line).push((from..to, value.clone()));
            }
        }
    }
}

fn append(to: &mut Rich, more: &Rich) {
    let start = to.text.len();
    to.text.push_str(&more.text);
    to.spans.extend(more.spans.iter().map(|(at, face)| (start + at.start..start + at.end, *face)));
    to.links.extend(more.links.iter().map(|(at, link)| (start + at.start..start + at.end, link.clone())));
}

/// 表の欄は 1 行にする。改行とタブは、どちらも 1 バイトの空白に替えられる。
fn one_line(rich: &Rich) -> Rich {
    Rich { text: rich.text.replace(['\n', '\t'], " "), ..rich.clone() }
}
