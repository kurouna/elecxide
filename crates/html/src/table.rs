//! 表の欄を、段と列にそろえる。

use constants::preview::ITEM_MARKS;
use document::{Align, Block, Content, Rich, TableRow};
use style::Face;

/// 1 つの表の、段と列を掛けた数の上限。
const MAX_CELLS: usize = 1 << 18;

pub struct Row {
    pub line: usize,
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
    let rows = rows.into_iter().map(|Row { line, cells }| {
        let mut placed = vec![Rich::default(); columns];
        placer.row(&cells, |column, cell| {
            aligns[column] = aligns[column].or(cell.align);
            for block in &cell.blocks {
                flatten(block, &mut placed[column], &mut ids);
            }
        });
        TableRow { line, cells: placed }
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
        most = most.max(placer.row(&row.cells, |_, _| {}));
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
}

impl Placer {
    /// 返すのは、使った列の数。
    fn row(&mut self, cells: &[Cell], mut place: impl FnMut(usize, &Cell)) -> usize {
        let mut column = 0;
        let mut taken = std::mem::take(&mut self.below);
        let mut below: Vec<_> = taken.iter().map(|rows| rows.saturating_sub(1)).collect();
        for cell in cells {
            while taken.get(column).is_some_and(|rows| *rows > 0) {
                column += 1;
            }
            place(column, cell);
            let end = column + cell.across;
            if below.len() < end {
                below.resize(end, 0);
                taken.resize(end, 0);
            }
            below[column..end].fill(cell.down - 1);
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
        Content::Group(blocks) => blocks.iter().all(is_flat),
        Content::List { items, .. } => items.iter().all(|item| item.blocks.iter().all(is_flat)),
        _ => false,
    }
}

fn flatten(block: &Block, out: &mut Rich, ids: &mut Vec<String>) {
    ids.extend(block.id.clone());
    match &block.content {
        Content::Paragraph(text) | Content::Figure { text, .. } => {
            begin_line(out);
            append(out, text);
        }
        Content::Group(blocks) => blocks.iter().for_each(|block| flatten(block, out, ids)),
        Content::List { first, items, .. } => {
            for (i, item) in items.iter().enumerate() {
                begin_line(out);
                let mark = match (item.check, first) {
                    (Some(true), _) => "☑ ".to_owned(),
                    (Some(false), _) => "☐ ".to_owned(),
                    (None, Some(first)) => format!("{}. ", first.saturating_add(i as u64)),
                    (None, None) => format!("{} ", ITEM_MARKS[0]),
                };
                append(
                    out,
                    &Rich { spans: vec![(0..mark.trim_end().len(), Face::ListMark)], ..Rich::plain(mark) },
                );
                item.blocks.iter().for_each(|block| flatten(block, out, ids));
            }
        }
        _ => {}
    }
}

/// 印の後ろなら、同じ行に続ける。
fn begin_line(out: &mut Rich) {
    if !out.text.is_empty() && !out.text.ends_with(' ') {
        out.text.push('\n');
    }
}

fn append(to: &mut Rich, more: &Rich) {
    let start = to.text.len();
    to.text.push_str(&more.text);
    to.spans.extend(more.spans.iter().map(|(at, face)| (start + at.start..start + at.end, *face)));
    to.links.extend(more.links.iter().map(|(at, link)| (start + at.start..start + at.end, link.clone())));
}
