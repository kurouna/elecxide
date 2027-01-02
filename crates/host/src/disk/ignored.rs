//! `.gitignore` と `.ignore` に書いてあるもの。
//!
//! `ignore` クレートに読ませると、リンクになったファイルの先まで開く。先がネットワークの上なら、フォルダを調べただけで
//! 相手に名乗ってしまう。だから自分で読み、書いてあることの読み解きだけを任せる。

use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use constants::search::MAX_IGNORE_FILE_BYTES;
use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::{local, repository};

/// どこの作業ツリーでも読むものと、git のもの。先のものが勝つ。
const NAMES: [&str; 2] = [".ignore", ".gitignore"];

/// 1 つのフォルダに書いてあるものと、その上。
struct Rules {
    own: Vec<Gitignore>,
    up: Option<Arc<Rules>>,
}

pub struct Ignored {
    /// 作業ツリーのいちばん上。これより上は見ない。
    root: PathBuf,
    /// 作業ツリーでなければ、`.gitignore` は使わない。
    names: &'static [&'static str],
    folders: Mutex<HashMap<PathBuf, Arc<Rules>>>,
    /// この作業ツリーだけのものと、使う人の決めたもの。フォルダのものより弱い。
    last: [Gitignore; 2],
}

impl Ignored {
    /// `chosen` は、使う人がどの保管庫にも決めたファイル (`core.excludesFile`)。
    pub fn of(dir: &Path, chosen: Option<&Path>) -> Self {
        let root = repository::root(dir);
        let is_tree = local::metadata(&root.join(".git")).is_some();
        let excluded = repository::excludes(dir).and_then(|(root, file)| read(&root, &file));
        // 設定を別の所で管理して、リンクを置く人がいる
        let chosen = chosen.and_then(local::followed).and_then(|file| read(&root, &file));
        Self {
            root,
            names: if is_tree { &NAMES } else { &NAMES[..1] },
            folders: Mutex::default(),
            last: [excluded, chosen].map(|rules| rules.unwrap_or_else(Gitignore::empty)),
        }
    }

    pub fn has(&self, path: &Path, is_dir: bool) -> bool {
        let mut rules = path.parent().map(|dir| self.rules(dir));
        while let Some(level) = rules {
            if let Some(answer) = level.own.iter().find_map(|own| told(own, path, is_dir)) {
                return answer;
            }
            rules = level.up.clone();
        }
        self.last.iter().find_map(|last| told(last, path, is_dir)).unwrap_or(false)
    }

    fn rules(&self, dir: &Path) -> Arc<Rules> {
        let known =
            |dir: &Path| self.folders.lock().unwrap_or_else(PoisonError::into_inner).get(dir).cloned();
        if let Some(rules) = known(dir) {
            return rules;
        }
        // 上から順に読む
        let inside = dir.ancestors().take_while(|above| above.starts_with(&self.root));
        let mut up = None;
        for dir in inside.collect::<Vec<_>>().into_iter().rev() {
            let rules = known(dir).unwrap_or_else(|| {
                let own = self.names.iter().filter_map(|name| read(dir, &dir.join(name))).collect();
                let rules = Arc::new(Rules { own, up: up.take() });
                let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
                folders.insert(dir.to_owned(), rules.clone());
                rules
            });
            up = Some(rules);
        }
        up.unwrap_or_else(|| Arc::new(Rules { own: Vec::new(), up: None }))
    }
}

fn told(rules: &Gitignore, path: &Path, is_dir: bool) -> Option<bool> {
    match rules.matched(path, is_dir) {
        Match::None => None,
        Match::Ignore(_) => Some(true),
        Match::Whitelist(_) => Some(false),
    }
}

/// 読めない行は無いものとする。`dir` までは使う人が選んだ道なので、ファイルそのものがリンクでないことだけを見る。
fn read(dir: &Path, file: &Path) -> Option<Gitignore> {
    fs::symlink_metadata(file).ok().filter(|m| m.is_file())?;
    let bytes = local::read_within(File::open(file).ok()?, MAX_IGNORE_FILE_BYTES).ok()??;
    let mut rules = GitignoreBuilder::new(dir);
    for line in String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').lines() {
        let _ = rules.add_line(None, line);
    }
    rules.build().ok()
}
