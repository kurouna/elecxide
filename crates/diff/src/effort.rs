//! どこまで手間を掛けるか。

use crate::{Change, changes, lines, myers, slide};

/// 比べる手間の上限と、途中でやめる口。上限を変えても、答えはいつも正しい。違う所が最少とは限らなくなるだけ。
#[derive(Clone, Copy)]
pub struct Effort<'a> {
    /// 1 度の探索で、書き換えてみる回数と、同じものをたどる回数の、それぞれの上限。
    pub work: usize,
    /// 行の最少の答えを求めてみるときに、長くても片側からこれだけは書き換えてみる。
    pub hopeful_steps: usize,
    /// 分けながら比べるときに、長くても片側からこれだけは書き換えてみる。0 は 1 と同じ。
    pub fewest_steps: usize,
    /// 真を返したら、答えを求めずにやめる。何度も聞くので、すぐ答えるものにする。
    pub stop: &'a dyn Fn() -> bool,
}

/// 頼まれて、途中でやめた。
#[derive(Debug)]
pub(crate) struct Stopped;

impl Default for Effort<'_> {
    /// `work` は、長さの和が 8,000 までなら、どれほど違っても届かない。だから答えは最少になる。
    /// `hopeful_steps` は、目印になる行が無くても、これより短いかたまりが動いただけなら最少の答えになる数。
    /// あきらめるまで 10 ms ほど。
    fn default() -> Self {
        Self { work: 1 << 25, hopeful_steps: 1500, fewest_steps: 256, stop: &|| false }
    }
}

impl<'a> Effort<'a> {
    /// ふつうに手間を掛けるが、`stop` が真を返したらやめる。
    pub fn until(stop: &'a dyn Fn() -> bool) -> Self {
        Self { stop, ..Self::default() }
    }

    /// [`symbols`](crate::symbols) と同じ。やめたら `None`。
    pub fn symbols<T: Copy + Eq>(self, old: &[T], new: &[T]) -> Option<Vec<Change>> {
        let mut runs = Vec::new();
        let steps = self.fair_steps(old.len() + new.len());
        myers::matches(old, new, self, steps, &mut |run| runs.push(run)).ok()?;
        Some(slide::settle(changes(runs, old.len(), new.len()), old, new, |_, _| 0))
    }

    /// [`lines_shown_as`](crate::lines_shown_as) と同じ。やめたら `None`。
    pub fn lines_shown_as(self, keys: [&[&str]; 2], shown: [&[&str]; 2]) -> Option<Vec<Change>> {
        lines::shown_as(keys, shown, self).ok()
    }

    /// 分けながら最後まで比べても、全体の手間が長さの 2 乗では増えない、片側から書き換える回数。
    pub(crate) fn fair_steps(self, len: usize) -> usize {
        self.fewest_steps.max(self.work / len.max(1)).max(1)
    }

    /// 最少の答えを求めてみるときの、片側から書き換える回数。`d` 回までに、`d` の 2 乗ほどの升目を調べる。
    pub(crate) fn hopeful_steps(self, len: usize) -> usize {
        self.hopeful_steps.max(self.fair_steps(len))
    }

    pub(crate) fn go_on(self) -> Result<(), Stopped> {
        if (self.stop)() { Err(Stopped) } else { Ok(()) }
    }
}
