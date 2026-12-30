//! 永続ピース木。
//!
//! 節ごとに 1 つの piece を持つ AVL 木で、節は `Arc` で共有する。編集は根から編集箇所までの節だけを作り直すので、
//! 写しを取るのは参照を 1 つ増やすだけで済み、別スレッドは編集中も自分の写しを読める。

use std::sync::Arc;

use constants::text::{MAX_PIECE_BYTES, MERGE_PIECE_BYTES};

/// 書き換えない本文の塊の一部分。
#[derive(Clone)]
pub(crate) struct Piece {
    source: Arc<String>,
    start: usize,
    len: usize,
    newlines: usize,
}

impl Piece {
    fn new(source: Arc<String>, start: usize, len: usize) -> Self {
        let newlines = count_newlines(&source[start..start + len]);
        Self { source, start, len, newlines }
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.source[self.start..self.start + self.len]
    }

    /// `at` は文字の境界。
    fn split(&self, at: usize) -> (Self, Self) {
        let left = Self::new(self.source.clone(), self.start, at);
        let right = Self {
            source: self.source.clone(),
            start: self.start + at,
            len: self.len - at,
            newlines: self.newlines - left.newlines,
        };
        (left, right)
    }
}

pub(crate) struct Node {
    piece: Piece,
    left: Tree,
    right: Tree,
    height: u8,
    bytes: usize,
    newlines: usize,
}

#[derive(Clone, Default)]
pub(crate) struct Tree(Option<Arc<Node>>);

fn count_newlines(s: &str) -> usize {
    memchr::memchr_iter(b'\n', s.as_bytes()).count()
}

impl Tree {
    pub(crate) fn from_string(s: String) -> Self {
        Self::build(&pieces_of(Arc::new(s)))
    }

    pub(crate) fn bytes(&self) -> usize {
        self.0.as_ref().map_or(0, |n| n.bytes)
    }

    pub(crate) fn newlines(&self) -> usize {
        self.0.as_ref().map_or(0, |n| n.newlines)
    }

    fn height(&self) -> u8 {
        self.0.as_ref().map_or(0, |n| n.height)
    }

    /// 並んだ piece から釣り合った木を作る。
    fn build(pieces: &[Piece]) -> Self {
        if pieces.is_empty() {
            return Self::default();
        }
        let mid = pieces.len() / 2;
        Self::node(Self::build(&pieces[..mid]), pieces[mid].clone(), Self::build(&pieces[mid + 1..]))
    }

    fn node(left: Self, piece: Piece, right: Self) -> Self {
        Self(Some(Arc::new(Node {
            height: 1 + left.height().max(right.height()),
            bytes: left.bytes() + piece.len + right.bytes(),
            newlines: left.newlines() + piece.newlines + right.newlines(),
            left,
            right,
            piece,
        })))
    }

    /// 高さの差が 2 までの左右を、回転して釣り合わせる。
    fn balanced(left: Self, piece: Piece, right: Self) -> Self {
        let (hl, hr) = (left.height(), right.height());
        if hl > hr + 1
            && let Some(l) = &left.0
        {
            if l.left.height() >= l.right.height() {
                return Self::node(
                    l.left.clone(),
                    l.piece.clone(),
                    Self::node(l.right.clone(), piece, right),
                );
            }
            if let Some(lr) = &l.right.0 {
                return Self::node(
                    Self::node(l.left.clone(), l.piece.clone(), lr.left.clone()),
                    lr.piece.clone(),
                    Self::node(lr.right.clone(), piece, right),
                );
            }
        }
        if hr > hl + 1
            && let Some(r) = &right.0
        {
            if r.right.height() >= r.left.height() {
                return Self::node(Self::node(left, piece, r.left.clone()), r.piece.clone(), r.right.clone());
            }
            if let Some(rl) = &r.left.0 {
                return Self::node(
                    Self::node(left, piece, rl.left.clone()),
                    rl.piece.clone(),
                    Self::node(rl.right.clone(), r.piece.clone(), r.right.clone()),
                );
            }
        }
        Self::node(left, piece, right)
    }

    /// 高さがいくら違っていてもよい左右を、間の piece とつなぐ。
    fn join(left: Self, piece: Piece, right: Self) -> Self {
        let (hl, hr) = (left.height(), right.height());
        match (&left.0, &right.0) {
            (Some(l), _) if hl > hr + 1 => {
                Self::balanced(l.left.clone(), l.piece.clone(), Self::join(l.right.clone(), piece, right))
            }
            (_, Some(r)) if hr > hl + 1 => {
                Self::balanced(Self::join(left, piece, r.left.clone()), r.piece.clone(), r.right.clone())
            }
            _ => Self::node(left, piece, right),
        }
    }

    fn concat(left: Self, right: Self) -> Self {
        match left.pop_last() {
            Some((rest, last)) => Self::join(rest, last, right),
            None => right,
        }
    }

    fn pop_last(&self) -> Option<(Self, Piece)> {
        let n = self.0.as_ref()?;
        Some(match n.right.pop_last() {
            Some((rest, last)) => (Self::balanced(n.left.clone(), n.piece.clone(), rest), last),
            None => (n.left.clone(), n.piece.clone()),
        })
    }

    fn pop_first(&self) -> Option<(Piece, Self)> {
        let n = self.0.as_ref()?;
        Some(match n.left.pop_first() {
            Some((first, rest)) => (first, Self::balanced(rest, n.piece.clone(), n.right.clone())),
            None => (n.piece.clone(), n.right.clone()),
        })
    }

    /// `at` は文字の境界で、本文の長さ以下。
    fn split(&self, at: usize) -> (Self, Self) {
        let Some(n) = &self.0 else { return Default::default() };
        let left = n.left.bytes();
        if at <= left {
            let (a, b) = n.left.split(at);
            return (a, Self::join(b, n.piece.clone(), n.right.clone()));
        }
        if at >= left + n.piece.len {
            let (a, b) = n.right.split(at - left - n.piece.len);
            return (Self::join(n.left.clone(), n.piece.clone(), a), b);
        }
        let (a, b) = n.piece.split(at - left);
        (Self::join(n.left.clone(), a, Self::default()), Self::join(Self::default(), b, n.right.clone()))
    }

    /// `start..end` を `s` に置き換えた木。両端は文字の境界。
    pub(crate) fn replaced(&self, start: usize, end: usize, s: &str) -> Self {
        let (mut left, rest) = self.split(start);
        let (_, mut right) = rest.split(end - start);
        let mut middle = String::new();
        // 前後の小さい piece を巻き込んでまとめる。空になった所も隣どうしをまとめ直す。
        if let Some((rest, last)) = left.pop_last()
            && last.len + s.len() <= MERGE_PIECE_BYTES
        {
            middle.push_str(last.as_str());
            left = rest;
        }
        middle.push_str(s);
        if let Some((first, rest)) = right.pop_first()
            && middle.len() + first.len <= MERGE_PIECE_BYTES
        {
            middle.push_str(first.as_str());
            right = rest;
        }
        let mut out = left;
        for piece in pieces_of(Arc::new(middle)) {
            out = Self::join(out, piece, Self::default());
        }
        Self::concat(out, right)
    }

    /// `at` を含む塊と、その先頭の位置。末尾なら最後の塊。空の木では `None`。
    pub(crate) fn chunk_at(&self, at: usize) -> Option<(&str, usize)> {
        let mut node = self.0.as_deref()?;
        let mut base = 0;
        loop {
            let start = base + node.left.bytes();
            let end = start + node.piece.len;
            let next = if at < start {
                &node.left
            } else if at >= end && node.right.0.is_some() {
                base = end;
                &node.right
            } else {
                return Some((node.piece.as_str(), start));
            };
            match &next.0 {
                Some(n) => node = n,
                None => return Some((node.piece.as_str(), start)),
            }
        }
    }

    /// `at` より前にある改行の数。
    pub(crate) fn newlines_before(&self, at: usize) -> usize {
        let mut node = self.0.as_deref();
        let (mut at, mut count) = (at, 0);
        while let Some(n) = node {
            let left = n.left.bytes();
            if at < left {
                node = n.left.0.as_deref();
                continue;
            }
            count += n.left.newlines();
            at -= left;
            if at < n.piece.len {
                return count + memchr::memchr_iter(b'\n', &n.piece.as_str().as_bytes()[..at]).count();
            }
            count += n.piece.newlines;
            at -= n.piece.len;
            node = n.right.0.as_deref();
        }
        count
    }

    /// `nth` 番目 (1 始まり) の改行の直後の位置。無ければ `None`。
    pub(crate) fn after_newline(&self, nth: usize) -> Option<usize> {
        let mut node = self.0.as_deref();
        let (mut nth, mut base) = (nth, 0);
        while let Some(n) = node {
            let left = n.left.newlines();
            if nth <= left {
                node = n.left.0.as_deref();
                continue;
            }
            nth -= left;
            base += n.left.bytes();
            if nth <= n.piece.newlines {
                let at = memchr::memchr_iter(b'\n', n.piece.as_str().as_bytes()).nth(nth - 1)?;
                return Some(base + at + 1);
            }
            nth -= n.piece.newlines;
            base += n.piece.len;
            node = n.right.0.as_deref();
        }
        None
    }

    pub(crate) fn piece_count(&self) -> usize {
        self.0.as_ref().map_or(0, |n| 1 + n.left.piece_count() + n.right.piece_count())
    }

    /// 集計・釣り合い・piece の大きさの食い違い。正しい木では空。
    pub(crate) fn errors(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(n) = &self.0 {
            out.extend(n.left.errors());
            out.extend(n.right.errors());
            let (hl, hr) = (n.left.height(), n.right.height());
            let mut check = |ok: bool, what: &str| {
                if !ok {
                    out.push(format!(
                        "{what} (piece {:?})",
                        n.piece.as_str().chars().take(12).collect::<String>()
                    ));
                }
            };
            check(hl.abs_diff(hr) <= 1, "unbalanced");
            check(n.height == 1 + hl.max(hr), "height");
            check(n.piece.len > 0, "empty piece");
            check(n.piece.len <= MAX_PIECE_BYTES, "oversized piece");
            check(n.piece.newlines == count_newlines(n.piece.as_str()), "piece newlines");
            check(n.bytes == n.left.bytes() + n.piece.len + n.right.bytes(), "bytes");
            check(n.newlines == n.left.newlines() + n.piece.newlines + n.right.newlines(), "newlines");
        }
        out
    }
}

/// 文字の境界で `MAX_PIECE_BYTES` 以下に分ける。空なら piece は無い。
fn pieces_of(source: Arc<String>) -> Vec<Piece> {
    let mut out = Vec::with_capacity(source.len() / MAX_PIECE_BYTES + 1);
    let mut start = 0;
    while start < source.len() {
        let end = source.floor_char_boundary(start + MAX_PIECE_BYTES);
        out.push(Piece::new(source.clone(), start, end - start));
        start = end;
    }
    out
}
