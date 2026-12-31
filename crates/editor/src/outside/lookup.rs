//! 裏で調べることと、その答え。ふつうはフォルダごとに覚える。

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::event::Request;

#[derive(Debug)]
struct Known<T> {
    /// 調べ直す間は、前の答えを使う。
    answer: Option<T>,
    asked: Option<Request>,
    is_stale: bool,
}

#[derive(Debug)]
pub(crate) struct Lookup<T, K = PathBuf> {
    all: BTreeMap<K, Known<T>>,
    /// 答えが変わるたびに増える。
    pub version: u64,
    /// 調べ直すことになるたびに増える。
    pub doubts: u64,
}

impl<T, K> Default for Lookup<T, K> {
    fn default() -> Self {
        Self { all: BTreeMap::new(), version: 0, doubts: 0 }
    }
}

impl<T: PartialEq, K: Ord> Lookup<T, K> {
    pub fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&T>
    where
        K: Borrow<Q>,
    {
        self.all.get(key)?.answer.as_ref()
    }

    /// まだ知らないか、古くなっていて、頼んでもいない。
    pub fn wants<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.all.get(key).is_none_or(|k| k.asked.is_none() && k.is_stale)
    }

    pub fn asked(&mut self, key: K, request: Request) {
        let known = self.all.entry(key).or_insert(Known { answer: None, asked: None, is_stale: false });
        (known.asked, known.is_stale) = (Some(request), false);
    }

    /// この頼みごとで調べているもの。
    pub fn asked_for(&self, request: Request) -> Option<&K> {
        self.all.iter().find(|(_, k)| k.asked == Some(request)).map(|(key, _)| key)
    }

    pub fn answered(&mut self, request: Request, answer: T) {
        if let Some(known) = self.all.values_mut().find(|k| k.asked == Some(request)) {
            known.asked = None;
            // 古い答えなら、同じでも知らせる。知らせないと、調べ直すきっかけが無くなる
            self.version += u64::from(known.is_stale || known.answer.as_ref() != Some(&answer));
            known.answer = Some(answer);
        }
    }

    /// この頼みごとは、答えずに終わった。前の答えがあれば、使い続ける。無ければ、まだ調べていないことにし、調べていたものを返す。
    pub fn withheld(&mut self, request: Request) -> Option<K> {
        if let Some(known) = self.all.values_mut().find(|k| k.asked == Some(request) && k.answer.is_some()) {
            known.asked = None;
            // 待つ間に、また調べることになっていれば、知らせる
            self.version += u64::from(known.is_stale);
            return None;
        }
        self.version += 1;
        self.all.extract_if(.., |_, k| k.asked == Some(request)).next().map(|(key, _)| key)
    }

    /// 要らなくなった答えを忘れる。調べている途中のものは残す。
    pub fn keep(&mut self, is_wanted: impl Fn(&K, &T) -> bool) {
        let before = self.all.len();
        self.all.retain(|key, k| k.answer.as_ref().is_none_or(|answer| is_wanted(key, answer)));
        self.version += u64::from(self.all.len() < before);
    }

    /// 外で変わったかもしれない。次に使うときに調べ直す。
    pub fn doubt(&mut self) {
        self.doubts += 1;
        self.all.values_mut().for_each(|k| k.is_stale = true);
    }
}
