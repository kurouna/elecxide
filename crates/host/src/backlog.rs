//! 1 本のスレッドが順に片付ける仕事の列。同じ相手への仕事は、まだ手を付けていなければ 1 つにまとめる。

use std::collections::VecDeque;

pub struct Backlog<K, J> {
    jobs: VecDeque<(K, J)>,
    /// 要らなくなった相手。片付ける側が、取っておいたものを捨てる。
    gone: Vec<K>,
}

impl<K, J> Default for Backlog<K, J> {
    fn default() -> Self {
        Self { jobs: VecDeque::new(), gone: Vec::new() }
    }
}

impl<K: PartialEq + Clone, J> Backlog<K, J> {
    /// 仕事を頼む。`merge` は、まだ待っている同じ相手への仕事を受け取り、1 つにまとめる。順番は変わらない。
    pub fn put(&mut self, key: K, merge: impl FnOnce(Option<J>) -> J) {
        match self.jobs.iter().position(|(k, _)| *k == key) {
            Some(at) => {
                let waiting = self.jobs.remove(at).map(|(_, job)| job);
                self.jobs.insert(at, (key, merge(waiting)));
            }
            None => self.jobs.push_back((key, merge(None))),
        }
    }

    /// 相手が要らなくなった。待っている仕事は、ここで捨てる。後で捨てると、この後に頼まれた仕事まで消える。
    pub fn forget(&mut self, key: K) {
        self.jobs.retain(|(k, _)| *k != key);
        self.gone.push(key);
    }

    pub fn take_gone(&mut self) -> Vec<K> {
        std::mem::take(&mut self.gone)
    }

    pub fn is_gone(&self, key: &K) -> bool {
        self.gone.contains(key)
    }

    pub fn pop(&mut self) -> Option<(K, J)> {
        self.jobs.pop_front()
    }

    /// まだ手を付けていない仕事。
    pub fn waiting(&self, key: &K) -> Option<&J> {
        self.jobs.iter().find(|(k, _)| k == key).map(|(_, job)| job)
    }
}
