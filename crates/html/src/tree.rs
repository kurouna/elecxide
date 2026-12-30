//! 組み立てている途中の `Document`。

use constants::preview::MAX_DEPTH;
use document::{Align, Block, Content, Document, Item};

use crate::table::{Cell, Row, laid_out};

/// 中にほかのかたまりを持つもの。
enum Kind {
    Root,
    Quote,
    List { first: Option<u64>, is_loose: bool, items: Vec<Item> },
    Item { check: Option<bool> },
    Table { rows: Vec<Row>, section: usize },
    Row { align: Option<Align>, cells: Vec<Cell> },
    Cell(Cell),
}

impl Kind {
    /// 入れる並びや表と、必ず組にするもの。
    fn is_part(&self) -> bool {
        matches!(self, Self::Item { .. } | Self::Row { .. } | Self::Cell(_))
    }
}

struct Level {
    kind: Kind,
    line: usize,
    /// 始まる前に待っていた名前。
    ids: Vec<String>,
    blocks: Vec<Block>,
}

/// `open_…` が返すのは足した段の数で、同じ数だけ `close` する。深すぎれば足さず、中身を今の所に並べる。
pub struct Tree {
    /// 外側から順。空にはならない。
    levels: Vec<Level>,
    /// まだ付ける相手の無い名前。
    ids: Vec<String>,
}

impl Tree {
    pub fn new() -> Self {
        let root = Level { kind: Kind::Root, line: 0, ids: Vec::new(), blocks: Vec::new() };
        Self { levels: vec![root], ids: Vec::new() }
    }

    /// 次に置くものに付ける。
    pub fn name(&mut self, id: String) {
        self.ids.push(id);
    }

    /// 待っている名前を付けて置く。
    pub fn place(&mut self, line: usize, content: Content) {
        self.place_all(vec![Block::new(line, content)]);
    }

    /// 名前は、最初のものに付ける。
    fn place_all(&mut self, mut blocks: Vec<Block>) {
        if let Some(first) = blocks.first_mut() {
            first.ids.splice(0..0, self.ids.drain(..));
        }
        blocks.into_iter().for_each(|block| self.add(block));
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

    fn innermost(&self) -> Option<&Kind> {
        self.levels.last().map(|level| &level.kind)
    }

    fn open(&mut self, kind: Kind, line: usize) -> usize {
        if self.levels.len() > MAX_DEPTH && !kind.is_part() {
            return 0;
        }
        let ids = if kind.is_part() { Vec::new() } else { std::mem::take(&mut self.ids) };
        self.levels.push(Level { kind, line, ids, blocks: Vec::new() });
        1
    }

    pub fn open_quote(&mut self, line: usize) -> usize {
        self.open(Kind::Quote, line)
    }

    pub fn open_list(&mut self, first: Option<u64>, line: usize) -> usize {
        self.open(Kind::List { first, is_loose: false, items: Vec::new() }, line)
    }

    pub fn open_item(&mut self, line: usize) -> usize {
        let is_in_list = matches!(self.innermost(), Some(Kind::List { .. }));
        // 並びの外の項目も、印を付けて見せる
        let list = if is_in_list { 0 } else { self.open_list(None, line) };
        if is_in_list || list > 0 { list + self.open(Kind::Item { check: None }, line) } else { 0 }
    }

    pub fn open_table(&mut self, line: usize) -> usize {
        self.open(Kind::Table { rows: Vec::new(), section: 0 }, line)
    }

    /// 表の `thead` などが、始まったか終わった。
    pub fn divide_table(&mut self) {
        if let Some(Kind::Table { section, .. }) = self.levels.last_mut().map(|l| &mut l.kind) {
            *section += 1;
        }
    }

    pub fn open_row(&mut self, align: Option<Align>, line: usize) -> usize {
        let is_in_table = matches!(self.innermost(), Some(Kind::Table { .. }));
        if is_in_table { self.open(Kind::Row { align, cells: Vec::new() }, line) } else { 0 }
    }

    pub fn open_cell(&mut self, cell: Cell, line: usize) -> usize {
        let is_in_row = matches!(self.innermost(), Some(Kind::Row { .. }));
        if is_in_row { self.open(Kind::Cell(cell), line) } else { 0 }
    }

    /// 今の段より前に、段がある。
    pub fn has_rows(&self) -> bool {
        matches!(&self.levels[..], [.., Level { kind: Kind::Table { rows, .. }, .. }, _] if !rows.is_empty())
    }

    /// 今の項目に四角を付ける。中身がもうあれば、付けずに `false`。
    pub fn check_item(&mut self, is_checked: bool) -> bool {
        match self.levels.last_mut() {
            Some(Level { kind: Kind::Item { check: check @ None }, blocks, .. }) if blocks.is_empty() => {
                *check = Some(is_checked);
                true
            }
            _ => false,
        }
    }

    /// 段落の印のある項目の並びは、間を空ける。
    pub fn loosen(&mut self) {
        if let [.., list, Level { kind: Kind::Item { .. }, .. }] = &mut self.levels[..]
            && let Kind::List { is_loose, .. } = &mut list.kind
        {
            *is_loose = true;
        }
    }

    pub fn close(&mut self) {
        if self.levels.len() < 2 {
            return;
        }
        let Some(Level { kind, line, ids, blocks }) = self.levels.pop() else { return };
        // 前から待っていた名前が先。長いほうを動かすと、名前だけを並べた文書で 2 乗の時間が掛かる
        if !ids.is_empty() {
            let inner = std::mem::replace(&mut self.ids, ids);
            self.ids.extend(inner);
        }
        let outer = self.levels.last_mut().map(|level| &mut level.kind);
        match (kind, outer) {
            (Kind::Item { check }, Some(Kind::List { items, .. })) => {
                items.push(Item { line, check, blocks })
            }
            (Kind::Cell(cell), Some(Kind::Row { align, cells })) => {
                cells.push(Cell { blocks, align: cell.align.or(*align), ..cell });
            }
            (Kind::Row { cells, .. }, Some(Kind::Table { rows, section })) if !cells.is_empty() => {
                rows.push(Row { line, section: *section, cells });
            }
            (Kind::Quote, _) if !blocks.is_empty() => self.place(line, Content::Quote(blocks)),
            (Kind::List { first, is_loose, items }, _) if !items.is_empty() => {
                self.place(line, Content::List { first, is_loose, items });
            }
            (Kind::Table { rows, .. }, _) => {
                blocks.into_iter().for_each(|block| self.add(block));
                match laid_out(rows) {
                    Ok((table, inner)) => {
                        self.ids.extend(inner);
                        self.place(line, table);
                    }
                    Err(blocks) => self.place_all(blocks),
                }
            }
            _ => {}
        }
    }

    pub fn finish(mut self) -> Document {
        debug_assert_eq!(self.levels.len(), 1, "開いた段は、開いた要素が閉じる");
        let mut blocks = self.levels.pop().map(|root| root.blocks).unwrap_or_default();
        // 終わりに置いた目印は、最後のかたまりを指す
        if let Some(last) = blocks.last_mut() {
            last.ids.append(&mut self.ids);
        }
        Document { blocks }
    }
}
