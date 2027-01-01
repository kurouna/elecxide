use std::collections::HashSet;

use crate::status::Change;

/// `git log --format=` に渡す形。欄は 0x1f、記録は 0x1e で区切る。
pub const LOG_FORMAT: &str = "%H%x1f%h%x1f%an%x1f%ar%x1f%D%x1f%s%x1e";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub short: String,
    pub author: String,
    /// `3 days ago` のような形。
    pub age: String,
    /// ここを指すブランチやタグ。
    pub refs: Vec<String>,
    pub subject: String,
    /// まだ送っていない。
    pub is_unsent: bool,
}

impl Commit {
    /// `3 days ago` を `3d` のように縮める。
    pub fn short_age(&self) -> String {
        const UNITS: &[(&str, &str)] = &[
            ("sec", "s"),
            ("min", "m"),
            ("hour", "h"),
            ("day", "d"),
            ("week", "w"),
            ("month", "mo"),
            ("year", "y"),
        ];
        let mut words = self.age.split([' ', ',']);
        let (number, unit) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        UNITS
            .iter()
            .find(|(name, _)| unit.starts_with(name))
            .map_or(String::new(), |(_, u)| format!("{number}{u}"))
    }
}

/// まだ送っていないものの番号だけを、`LOG_FORMAT` の記録の前に並べる形。
pub const ID_FORMAT: &str = "%H%x1e";

/// `LOG_FORMAT` で書かれた記録。前に `ID_FORMAT` の番号があれば、それに印を付ける。
pub fn commits(output: &str) -> Vec<Commit> {
    let records = output.split('\u{1e}').map(|r| r.trim_start_matches('\n')).filter(|r| !r.is_empty());
    let (records, unsent): (Vec<_>, Vec<_>) = records.partition(|r| r.contains('\u{1f}'));
    let unsent: HashSet<_> = unsent.into_iter().collect();
    let commit = |record: &str| {
        let mut fields = record.split('\u{1f}').map(str::to_owned);
        let mut next = || fields.next();
        let id = next()?;
        Some(Commit {
            is_unsent: unsent.contains(&*id),
            id,
            short: next()?,
            author: next()?,
            age: next()?,
            refs: next()?.split(", ").filter(|r| !r.is_empty()).map(str::to_owned).collect(),
            subject: next()?,
        })
    };
    records.into_iter().filter_map(commit).collect()
}

/// コミットで変わったファイル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    pub change: Change,
    /// 名前を変えたのなら、元のパス。
    pub from: Option<String>,
}

/// `--name-status -z` の結果。
pub fn file_changes(output: &str) -> Vec<FileChange> {
    let mut fields = output.split('\0').map(|f| f.trim_start_matches('\n')).filter(|f| !f.is_empty());
    let mut changes = Vec::new();
    while let (Some(letters), Some(mut path)) = (fields.next(), fields.next()) {
        let change = Change::of(letters.chars().next().unwrap_or('M'));
        let mut from = None;
        if change == Change::Renamed {
            // 元の名前の後に、今の名前が続く
            let Some(new) = fields.next() else { break };
            from = Some(std::mem::replace(&mut path, new).to_owned());
        }
        changes.push(FileChange { path: path.into(), change, from });
    }
    changes
}
