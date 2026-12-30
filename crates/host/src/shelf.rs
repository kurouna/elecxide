//! 使った順に並べ、合わせた大きさが上限を超えたら、しばらく使っていないものから捨てる棚。

pub struct Shelf<K, V> {
    /// 後ろほど最近使ったもの。
    items: Vec<(K, usize, V)>,
    limit: usize,
}

impl<K: PartialEq, V> Shelf<K, V> {
    pub fn new(limit: usize) -> Self {
        Self { items: Vec::new(), limit }
    }

    pub fn take(&mut self, key: &K) -> Option<V> {
        let at = self.items.iter().position(|(k, ..)| k == key)?;
        Some(self.items.remove(at).2)
    }

    /// 置く。1 つで上限を超えていても、今置いたものは残す。
    pub fn put(&mut self, key: K, size: usize, value: V) {
        self.items.retain(|(k, ..)| *k != key);
        self.items.push((key, size, value));
        let mut total: usize = self.items.iter().map(|(_, size, _)| size).sum();
        while total > self.limit && self.items.len() > 1 {
            total -= self.items.remove(0).1;
        }
    }
}
