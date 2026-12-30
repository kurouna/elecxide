//! 段落を幅に合わせて折り直す。
//!
//! 変えるのは語の間の空白と改行と行頭の飾りだけなので、カーソルもマークも同じ文字に付いていく。

use std::ops::Range;

use text::{SPACES, Text, Wrap, display_width, joins_without_space, sentence_ranges, wrap_breaks};

use crate::Edits;
use crate::paragraph::is_blank_line;

/// 折り直し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// この桁に収まるように折る。
    Column(usize),
    /// 文ごとに行を分け、長い文はこの桁で折る。
    Sentences(usize),
    /// 1 行につなぐ。
    Join,
}

/// 行頭の飾り (字下げ、引用、箇条書き、コメントの印) の長さ。折った行にも同じものを付ける。
pub fn fill_prefix(line: &str) -> usize {
    let indent = line.len() - line.trim_start_matches(SPACES).len();
    let rest = &line[indent..];
    let spaces_after = |mark: usize| {
        let after = &rest[mark..];
        mark + after.len() - after.trim_start_matches(SPACES).len()
    };
    if rest.starts_with("//") || rest.starts_with("/*") {
        return indent + spaces_after(2);
    }
    let marks = rest.len() - rest.trim_start_matches(['>', '#', '-', '*']).len();
    let end = spaces_after(marks);
    // 後ろに空白の無い記号は、本文の一部
    indent + if marks > 0 && end > marks { end } else { 0 }
}

/// 行の範囲にある段落を、それぞれ折り直す。
pub fn fill(text: &Text, lines: Range<usize>, how: Fill, tab_width: usize) -> Edits {
    let mut edits = Edits::new();
    let mut line = lines.start;
    while line < lines.end {
        if is_blank_line(text, line) {
            line += 1;
            continue;
        }
        let end = (line..lines.end).find(|l| is_blank_line(text, *l)).unwrap_or(lines.end);
        edits.extend(Paragraph::new(text, line..end).fill(how, tab_width));
        line = end;
    }
    edits
}

/// 打っている行が `column` を越えていれば折る。行末に打った空白は残す。
pub fn break_line(text: &Text, line: usize, column: usize, tab_width: usize) -> Edits {
    let source = text.line(line);
    let prefix = fill_prefix(&source);
    let content = source.trim_end_matches(SPACES);
    // 飾りだけで幅を使い切っていれば、折っても収まらない
    if content.len() <= prefix
        || display_width(content, tab_width) <= column
        || display_width(&source[..prefix], tab_width) >= column
    {
        return Edits::new();
    }
    let mut paragraph = Paragraph::new(text, line..line + 1);
    let Some(piece) = paragraph.pieces.first() else { return Edits::new() };
    paragraph.end = piece.source.end;
    paragraph.fill(Fill::Column(column), tab_width)
}

/// つないだ文字の中の 1 行分と、それが元の本文のどこにあるか。
struct Piece {
    joined: Range<usize>,
    source: Range<usize>,
}

struct Paragraph<'a> {
    text: &'a Text,
    end: usize,
    start: usize,
    indent: String,
    /// 飾りを外し、1 行につないだ中身。
    joined: String,
    pieces: Vec<Piece>,
}

impl<'a> Paragraph<'a> {
    fn new(text: &'a Text, lines: Range<usize>) -> Self {
        let first = text.line(lines.start);
        let indent = first[..fill_prefix(&first)].to_owned();
        let mut joined = String::new();
        let mut pieces = Vec::new();
        for line in lines.clone() {
            let source = text.line(line);
            let at = text.line_start(line);
            // 飾りだけの行は、飾りの後ろの空白が無いこともある
            let is_bare = source.trim_end_matches(SPACES) == indent.trim_end_matches(SPACES);
            let body = if is_bare {
                ""
            } else {
                source.strip_prefix(&indent).unwrap_or(source.trim_start_matches(SPACES))
            };
            let from = source.len() - body.len();
            let body = body.trim_end_matches(SPACES);
            if body.is_empty() {
                continue;
            }
            let meets = joined.chars().next_back().zip(body.chars().next());
            if meets.is_some_and(|(a, b)| !(joins_without_space(a) && joins_without_space(b))) {
                joined.push(' ');
            }
            let start = joined.len();
            joined.push_str(body);
            pieces.push(Piece { joined: start..joined.len(), source: at + from..at + from + body.len() });
        }
        let (start, end) = (text.line_start(lines.start), text.line_range(lines.end - 1).end);
        Self { text, start, end, indent, joined, pieces }
    }

    fn fill(&self, how: Fill, tab_width: usize) -> Edits {
        let whole = 0..self.joined.len();
        let wrap = |range: Range<usize>, column| self.wrap(range, column, tab_width);
        let rows: Vec<_> = match how {
            Fill::Join => vec![whole],
            Fill::Column(column) => wrap(whole, column),
            Fill::Sentences(column) => {
                sentence_ranges(&self.joined).into_iter().flat_map(|s| wrap(s, column)).collect()
            }
        };
        self.lay_out(&rows)
    }

    /// `joined` の一部を、飾りの分を除いた幅で行に分ける。
    fn wrap(&self, range: Range<usize>, column: usize, tab_width: usize) -> Vec<Range<usize>> {
        let source = &self.joined[range.clone()];
        let width = column.saturating_sub(display_width(&self.indent, tab_width)).max(1);
        let breaks =
            wrap_breaks(source, width as f32, Wrap::Paragraph, tab_width, &|g| display_width(g, 1) as f32);
        let starts = std::iter::once(0).chain(breaks.iter().copied());
        let ends = breaks.iter().copied().chain([source.len()]);
        let trimmed = |(from, to): (usize, usize)| {
            let row = &source[from..to];
            let lead = row.len() - row.trim_start_matches(SPACES).len();
            range.start + from + lead..range.start + from + row.trim_end_matches(SPACES).len().max(lead)
        };
        starts.zip(ends).map(trimmed).filter(|row| !row.is_empty()).collect()
    }

    /// 行の並びを、元の本文への編集にする。語はそのまま残し、間だけを書き換える。
    fn lay_out(&self, rows: &[Range<usize>]) -> Edits {
        let mut edits = Edits::new();
        let mut at = self.start;
        let mut put = |gap: Range<usize>, with: String| {
            if self.text.slice(gap.clone()) != with {
                edits.push((gap, with));
            }
        };
        let mut pieces = self.pieces.iter().peekable();
        for (n, row) in rows.iter().enumerate() {
            let mut from = row.start;
            while let Some(piece) = pieces.peek().filter(|p| p.joined.start < row.end) {
                if piece.joined.end > from {
                    let start = piece.joined.start.max(from);
                    let end = piece.joined.end.min(row.end);
                    let before = if from == row.start {
                        format!("{}{}", if n > 0 { "\n" } else { "" }, self.indent)
                    } else {
                        self.joined[from..start].to_owned()
                    };
                    let source = |joined: usize| piece.source.start + joined - piece.joined.start;
                    put(at..source(start), before);
                    (at, from) = (source(end), end);
                }
                if piece.joined.end > row.end {
                    break;
                }
                pieces.next();
            }
        }
        if !rows.is_empty() {
            put(at..self.end, String::new());
        }
        edits
    }
}
