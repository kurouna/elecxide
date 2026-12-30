//! 本文を別の内容にするために、書き換える所を行の単位で求める。

use std::ops::Range;

use imara_diff::sources::lines;
use imara_diff::{Algorithm, Diff, InternedInput};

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
        let input = InternedInput::new(lines(&old), lines(&new[head..new.len() - tail]));
        let mut diff = Diff::compute(Algorithm::Histogram, &input);
        diff.postprocess_lines(&input);
        let (old, new) = (starts(&old), starts(&new[head..new.len() - tail]));
        let range =
            |starts: &[usize], r: Range<u32>| head + starts[r.start as usize]..head + starts[r.end as usize];
        diff.hunks().map(|h| Difference { old: range(&old, h.before), new: range(&new, h.after) }).collect()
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

/// 行の頭と、最後に全体の長さ。
fn starts(s: &str) -> Vec<usize> {
    let mut starts: Vec<_> =
        std::iter::once(0).chain(memchr::memchr_iter(b'\n', s.as_bytes()).map(|i| i + 1)).collect();
    if starts.last() != Some(&s.len()) {
        starts.push(s.len());
    }
    starts
}
