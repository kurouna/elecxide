//! フォルダごとに裏で調べることと、その答え。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::event::Request;

#[derive(Debug)]
struct Known<T> {
    /// 調べ直す間は、前の答えを使う。
    answer: Option<T>,
    asked: Option<Request>,
    is_stale: bool,
}

#[derive(Debug)]
pub(crate) struct Lookup<T> {
    all: BTreeMap<PathBuf, Known<T>>,
    /// 答えが変わるたびに増える。
    pub version: u64,
    /// 調べ直すことになるたびに増える。
    pub doubts: u64,
}

impl<T> Default for Lookup<T> {
    fn default() -> Self {
        Self { all: BTreeMap::new(), version: 0, doubts: 0 }
    }
}

impl<T: PartialEq> Lookup<T> {
    pub fn get(&self, dir: &Path) -> Option<&T> {
        self.all.get(dir)?.answer.as_ref()
    }

    pub fn answers(&self) -> impl Iterator<Item = &T> {
        self.all.values().filter_map(|k| k.answer.as_ref())
    }

    /// まだ知らないか、古くなっていて、頼んでもいない。
    pub fn wants(&self, dir: &Path) -> bool {
        self.all.get(dir).is_none_or(|k| k.asked.is_none() && k.is_stale)
    }

    pub fn asked(&mut self, dir: PathBuf, request: Request) {
        let known = self.all.entry(dir).or_insert(Known { answer: None, asked: None, is_stale: false });
        (known.asked, known.is_stale) = (Some(request), false);
    }

    pub fn answered(&mut self, request: Request, answer: T) {
        if let Some(known) = self.all.values_mut().find(|k| k.asked == Some(request)) {
            known.asked = None;
            self.version += u64::from(known.answer.as_ref() != Some(&answer));
            known.answer = Some(answer);
        }
    }

    /// 外で変わったかもしれない。次に使うときに調べ直す。
    pub fn doubt(&mut self) {
        self.doubts += 1;
        self.all.values_mut().for_each(|k| k.is_stale = true);
    }
}
