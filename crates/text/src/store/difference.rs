//! 本文を別の内容にするために、書き換える所を行の単位で求める。

use std::ops::Range;

use constants::text::MAX_DIFFERENCE_LINES;

use crate::Text;

/// 書き換える 1 か所。`old` は今の本文、`new` は新しい内容での範囲。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

impl Difference {
    /// 前と後ろの同じ文字を除く。`old` と `new` は、それぞれの範囲の中身。残らなければ `None`。
    pub fn trimmed(self, old: &str, new: &str) -> Option<Self> {
        let same = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
            pairs.take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum()
        };
        let head = same(&mut old.chars().zip(new.chars()));
        let tail = same(&mut old[head..].chars().rev().zip(new[head..].chars().rev()));
        let cut = |r: Range<usize>| r.start + head..r.end - tail;
        let rest = Self { old: cut(self.old), new: cut(self.new) };
        (!rest.old.is_empty() || !rest.new.is_empty()).then_some(rest)
    }
}

impl Text {
    /// 見せている本文を `new` に変える編集。変わらない文字には触らないので、行の途中にあるカーソルや選択も残る。
    pub fn edits_to<'n>(&self, new: &'n str) -> Vec<(Range<usize>, &'n str)> {
        let trimmed = |d: Difference| {
            let old = self.slice(d.old.clone());
            let with = &new[d.new.clone()];
            d.trimmed(&old, with).map(|d| (d.old, &new[d.new]))
        };
        self.difference(new).into_iter().filter_map(trimmed).collect()
    }

    /// `new` にするために書き換える所を、前から順に。同じなら空。
    pub fn difference(&self, new: &str) -> Vec<Difference> {
        // やめるように言うものが無いので、必ず答えがある
        self.difference_until(new, &|| false).unwrap_or_default()
    }

    /// 前と後ろの同じ行を除いた、書き換える 1 か所。中は比べないので、いつも速い。同じなら `None`。
    pub fn rough_difference(&self, new: &str) -> Option<Difference> {
        let head = self.same_head(new);
        if head == self.len() && head == new.len() {
            return None;
        }
        let head = self.line_start(self.line_of(head));
        let tail = self.same_tail(new, self.len().min(new.len()) - head);
        let tail = self.whole_lines(new, tail);
        Some(Difference { old: head..self.len() - tail, new: head..new.len() - tail })
    }

    /// 同じものを求めるが、`stop` が真を返したら、途中でやめて `None` を返す。大きくて似ていないものは、何秒も掛かる。
    pub fn difference_until(&self, new: &str, stop: &dyn Fn() -> bool) -> Option<Vec<Difference>> {
        // 前と後ろの同じ所は、写さずに除く。大きなファイルも、たいていはこれでほとんど済む
        let Some(whole) = self.rough_difference(new) else { return Some(Vec::new()) };
        let head = whole.old.start;
        let added = memchr::memchr_iter(b'\n', &new.as_bytes()[whole.new.clone()]).count();
        if self.line_of(whole.old.end) - self.line_of(head) + added > MAX_DIFFERENCE_LINES {
            return Some(vec![whole]);
        }
        let old = self.slice(whole.old);
        let [old, new] = [&*old, &new[whole.new]].map(|s| s.split_inclusive('\n').collect::<Vec<_>>());
        let [a, b] = [starts(&old, head), starts(&new, head)];
        let range = |starts: &[usize], r: Range<usize>| starts[r.start]..starts[r.end];
        let changes = diff::Effort::until(stop).lines_shown_as([&old, &new], [&old, &new])?.into_iter();
        Some(changes.map(|c| Difference { old: range(&a, c.old), new: range(&b, c.new) }).collect())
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

    /// 後ろの同じ `tail` バイトのうち、どちらの側でも行頭から始まる分。
    fn whole_lines(&self, new: &str, tail: usize) -> usize {
        let at = self.len() - tail;
        let line = self.line_of(at);
        let is_start = new.len() == tail || new.as_bytes()[new.len() - tail - 1] == b'\n';
        if is_start && self.line_start(line) == at {
            return tail;
        }
        // 次の改行は同じ所の中なので、そこからは、どちらの側でも行頭
        if line + 1 < self.line_count() { self.len() - self.line_start(line + 1) } else { 0 }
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
