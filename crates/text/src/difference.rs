//! 本文を別の内容にするために、書き換える所を行の単位で求める。

use std::ops::Range;

use crate::Text;

/// 書き換える 1 か所。`old` は今の本文、`new` は新しい内容での範囲。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

impl Text {
    /// `new` にするために書き換える所を、前から順に。同じなら空。
    pub fn difference(&self, new: &str) -> Vec<Difference> {
        // 前と後ろの同じ所は、写さずに除く。大きなファイルも、たいていはこれでほとんど済む
        let head = self.same_head(new);
        if head == self.len() && head == new.len() {
            return Vec::new();
        }
        let head = self.line_start(self.line_of(head));
        let tail = self.same_tail(new, self.len().min(new.len()) - head);
        let tail = self.len() - self.next_line_start(self.len() - tail);
        let old = self.slice(head..self.len() - tail);
        let [old, new] =
            [&*old, &new[head..new.len() - tail]].map(|s| s.split_inclusive('\n').collect::<Vec<_>>());
        let [a, b] = [starts(&old, head), starts(&new, head)];
        let range = |starts: &[usize], r: Range<usize>| starts[r.start]..starts[r.end];
        let changes = diff::lines(&old, &new).into_iter();
        changes.map(|c| Difference { old: range(&a, c.old), new: range(&b, c.new) }).collect()
    }

    fn same_head(&self, new: &str) -> usize {
        let mut same = 0;
        for chunk in self.chunks(0..self.len()) {
            let pairs = chunk.bytes().zip(&new.as_bytes()[same..]);
            let len = pairs.take_while(|(a, b)| a == *b).count();
            same += len;
            if len < chunk.len() {
                break;
            }
        }
        same
    }

    fn same_tail(&self, new: &str, most: usize) -> usize {
        let mut same = 0;
        while same < most {
            let end = self.len() - same;
            let Some((chunk, start)) = self.chunk_at(end - 1) else { break };
            let part = &chunk.as_bytes()[..end - start];
            let pairs = part.iter().rev().zip(new.as_bytes()[..new.len() - same].iter().rev());
            let len = pairs.take(most - same).take_while(|(a, b)| a == b).count();
            same += len;
            if len < part.len() {
                break;
            }
        }
        same
    }

    /// `at` が行頭ならそのまま、途中なら次の行の頭。最後の行なら終わり。
    fn next_line_start(&self, at: usize) -> usize {
        let line = self.line_of(at);
        if self.line_start(line) == at {
            return at;
        }
        if line + 1 < self.line_count() { self.line_start(line + 1) } else { self.len() }
    }
}

/// `from` から並ぶ行の頭と、最後に終わり。
fn starts(lines: &[&str], from: usize) -> Vec<usize> {
    let ends = lines.iter().scan(from, |at, line| {
        *at += line.len();
        Some(*at)
    });
    std::iter::once(from).chain(ends).collect()
}
