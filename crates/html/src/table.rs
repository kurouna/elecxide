//! 表の欄を、段と列にそろえる。

use document::{Align, Block, Content, Rich, TableRow};
use style::Face;

/// 1 つの表の、段と列を掛けた数の上限。
const MAX_CELLS: usize = 1 << 18;

pub struct Row {
    pub line: usize,
    /// 何番目の `thead` や `tbody` か。欄は、そこを越えて続かない。
    pub section: usize,
    pub cells: Vec<Cell>,
}

pub struct Cell {
    pub blocks: Vec<Block>,
    pub is_head: bool,
    pub align: Option<Align>,
    /// 占める列と段の数。
    pub across: usize,
    pub down: usize,
}

/// 表と、欄の中にあった名前。表として見せられないものは、中身を順に並べる。
pub fn laid_out(rows: Vec<Row>) -> Result<(Content, Vec<String>), Vec<Block>> {
    let cells = || rows.iter().flat_map(|row| &row.cells);
    // 欄の中には 1 行の文字しか置けない。1 列で見出しの無いものは、並べるために使われた表
    let is_layout = rows.iter().all(|row| row.cells.len() < 2) && !cells().any(|cell| cell.is_head);
    let is_flat = cells().all(|cell| cell.blocks.iter().all(is_flat));
    let columns = if is_layout || !is_flat { None } else { columns_of(&rows) };
    let Some(columns) = columns else {
        return Err(rows.into_iter().flat_map(|row| row.cells).flat_map(|cell| cell.blocks).collect());
    };
    let mut aligns = vec![None; columns];
    let mut ids = Vec::new();
    let mut placer = Placer::default();
    let rows = rows.into_iter().map(|row| {
        let mut placed = vec![Rich::default(); columns];
        placer.row(&row, |column, cell| {
            aligns[column] = aligns[column].or(cell.align);
            let mut flat = Flat { text: Rich::default(), mark: None, depth: 0, ids: &mut ids };
            cell.blocks.iter().for_each(|block| flat.block(block));
            placed[column] = flat.text;
        });
        TableRow { line: row.line, cells: placed }
    });
    let rows = rows.collect();
    let columns = aligns.into_iter().map(Option::unwrap_or_default).collect();
    Ok((Content::Table { columns, rows }, ids))
}

/// 列の数。多すぎれば `None`。
fn columns_of(rows: &[Row]) -> Option<usize> {
    let mut placer = Placer::default();
    let mut most = 0;
    for row in rows {
        // 1 つの段だけで上限を超えるものは、並べてみない
        let across = row.cells.iter().fold(0, |sum: usize, cell| sum.saturating_add(cell.across));
        if across.saturating_mul(rows.len()) > MAX_CELLS {
            return None;
        }
        most = most.max(placer.row(row, |_, _| {}));
        if most.saturating_mul(rows.len()) > MAX_CELLS {
            return None;
        }
    }
    Some(most)
}

/// 上の段から続く欄を避けて、欄を置く列を決める。
#[derive(Default)]
struct Placer {
    /// 列ごとの、次の段から先へ続く数。
    below: Vec<usize>,
    section: usize,
}

impl Placer {
    /// 返すのは、使った列の数。
    fn row(&mut self, row: &Row, mut place: impl FnMut(usize, &Cell)) -> usize {
        let mut column = 0;
        let mut taken = std::mem::take(&mut self.below);
        if std::mem::replace(&mut self.section, row.section) != row.section {
            taken.clear();
        }
        let mut below: Vec<_> = taken.iter().map(|rows| rows.saturating_sub(1)).collect();
        for cell in &row.cells {
            while taken.get(column).is_some_and(|rows| *rows > 0) {
                column += 1;
            }
            place(column, cell);
            let end = column + cell.across;
            if below.len() < end {
                below.resize(end, 0);
                taken.resize(end, 0);
            }
            // 上から続く欄と重なってもよい。どちらも、書かれた段まで続く
            below[column..end].iter_mut().for_each(|rows| *rows = (*rows).max(cell.down - 1));
            column = end;
        }
        let used = taken.iter().rposition(|rows| *rows > 0).map_or(0, |last| last + 1).max(column);
        self.below = below;
        used
    }
}

/// 1 行の文字に直しても、意味が残る。
fn is_flat(block: &Block) -> bool {
    match &block.content {
        Content::Paragraph(_) | Content::Figure { .. } => true,
        Content::List { items, .. } => items.iter().all(|item| item.blocks.iter().all(is_flat)),
        _ => false,
    }
}

/// 欄の中身を、1 つの文字に並べる。
struct Flat<'a> {
    text: Rich,
    /// 次の行の頭に置く、項目の印。
    mark: Option<String>,
    /// 並びの中の深さ。
    depth: usize,
    /// 中にあった名前。
    ids: &'a mut Vec<String>,
}

impl Flat<'_> {
    fn block(&mut self, block: &Block) {
        self.ids.extend(block.ids.iter().cloned());
        match &block.content {
            Content::Paragraph(text) | Content::Figure { text, .. } => self.line(text),
            Content::List { first, items, .. } => {
                self.flush_mark();
                for (item, n) in items.iter().zip(0u64..) {
                    self.mark = Some(item.mark(first.map(|first| first.saturating_add(n)), self.depth));
                    self.depth += 1;
                    item.blocks.iter().for_each(|block| self.block(block));
                    self.depth -= 1;
                    self.flush_mark();
                }
            }
            _ => {}
        }
    }

    /// 印の横に文字が来ないなら、印だけの行にする。
    fn flush_mark(&mut self) {
        if let Some(mark) = &mut self.mark {
            mark.truncate(mark.trim_end().len());
            self.line(&Rich::default());
        }
    }

    fn line(&mut self, words: &Rich) {
        if !self.text.text.is_empty() {
            self.text.text.push('\n');
        }
        if let Some(mark) = self.mark.take() {
            let spans = vec![(0..mark.trim_end().len(), Face::ListMark)];
            self.text.append(&Rich { spans, ..Rich::plain(mark) });
        }
        self.text.append(words);
    }
}
