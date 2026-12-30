//! 開いているバッファと、使った順。

use std::collections::BTreeMap;
use std::ops::Index;

use crate::model::buffer::{Buffer, BufferId, BufferKind};

#[derive(Debug, Default)]
pub(crate) struct Buffers {
    all: BTreeMap<BufferId, Buffer>,
    /// 最近使ったものが先。
    recent: Vec<BufferId>,
    /// タブの並び。
    tabs: Vec<BufferId>,
    next: u32,
}

impl Index<BufferId> for Buffers {
    type Output = Buffer;

    fn index(&self, id: BufferId) -> &Buffer {
        &self.all[&id]
    }
}

impl Buffers {
    pub fn add(&mut self, buffer: Buffer) -> BufferId {
        let id = self.add_hidden(buffer);
        self.recent.push(id);
        self.tabs.push(id);
        id
    }

    /// 使った順にも一覧にも出ないバッファ。サイドバーの中身に使う。
    pub fn add_hidden(&mut self, buffer: Buffer) -> BufferId {
        let id = BufferId(self.next);
        self.next += 1;
        self.all.insert(id, buffer);
        id
    }

    pub fn remove(&mut self, id: BufferId) {
        self.all.remove(&id);
        self.recent.retain(|b| *b != id);
        self.tabs.retain(|b| *b != id);
    }

    /// タブの並び。開いた順で、使う人が変えられる。
    pub fn tabs(&self) -> &[BufferId] {
        &self.tabs
    }

    /// タブを `to` 番目へ動かす。
    pub fn move_tab(&mut self, id: BufferId, to: usize) {
        if let Some(from) = self.tabs.iter().position(|b| *b == id) {
            self.tabs.remove(from);
            self.tabs.insert(to.min(self.tabs.len()), id);
        }
    }

    pub fn get(&self, id: BufferId) -> Option<&Buffer> {
        self.all.get(&id)
    }

    pub fn get_mut(&mut self, id: BufferId) -> Option<&mut Buffer> {
        self.all.get_mut(&id)
    }

    pub fn contains(&self, id: BufferId) -> bool {
        self.all.contains_key(&id)
    }

    /// サイドバーの中身は含まない。
    pub fn iter(&self) -> impl Iterator<Item = (BufferId, &Buffer)> + Clone {
        self.all.iter().filter(|(_, b)| b.kind != BufferKind::Panel).map(|(id, b)| (*id, b))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Buffer> {
        self.all.values_mut()
    }

    pub fn ids(&self) -> impl Iterator<Item = BufferId> {
        self.iter().map(|(id, _)| id)
    }

    pub fn find(&self, matches: impl Fn(&Buffer) -> bool) -> Option<BufferId> {
        self.iter().find(|(_, b)| matches(b)).map(|(id, _)| id)
    }

    pub fn named(&self, name: &str) -> Option<BufferId> {
        self.find(|b| b.name == name)
    }

    /// 最近使った順。
    pub fn recent(&self) -> impl Iterator<Item = BufferId> {
        self.recent.iter().copied()
    }

    /// 最近使ったものの先頭にする。
    pub fn touch(&mut self, id: BufferId) {
        if self.recent.first() != Some(&id) {
            self.recent.retain(|b| *b != id);
            self.recent.insert(0, id);
        }
    }

    /// 消えていれば、最近使ったもの。
    pub fn resolve(&self, id: BufferId) -> (BufferId, &Buffer) {
        let id = if self.contains(id) { id } else { self.recent[0] };
        (id, &self[id])
    }

    /// 名前が重ならないようにする。`main.rs<2>` の形。
    pub fn unique_name(&self, name: &str, except: Option<BufferId>) -> String {
        let taken = |n: &str| self.iter().any(|(id, b)| Some(id) != except && b.name == n);
        if !taken(name) {
            return name.to_owned();
        }
        (2..).map(|n| format!("{name}<{n}>")).find(|n| !taken(n)).unwrap_or_default()
    }

    /// 本文の合計。
    pub fn total_bytes(&self) -> usize {
        self.all.values().map(|b| b.text().len()).sum()
    }
}
