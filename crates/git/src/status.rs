/// ファイルに起きたこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    Conflicted,
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
}

impl Change {
    /// 1 文字で見せる印。
    pub fn letter(self) -> &'static str {
        match self {
            Self::Conflicted => "!",
            Self::Modified => "M",
            Self::Added => "A",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Untracked => "U",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Conflicted => "In conflict",
            Self::Modified => "Modified",
            Self::Added => "Added",
            Self::Deleted => "Deleted",
            Self::Renamed => "Renamed",
            Self::Untracked => "Not tracked yet",
        }
    }

    /// 最後のコミットに無いファイルか。
    pub fn is_new(self) -> bool {
        matches!(self, Self::Added | Self::Untracked)
    }

    /// git の書く 1 文字から。
    pub(crate) fn of(letter: char) -> Self {
        match letter {
            'A' | 'C' => Self::Added,
            'D' => Self::Deleted,
            'R' => Self::Renamed,
            'U' => Self::Conflicted,
            _ => Self::Modified,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 作業ツリーのいちばん上からのパス。`/` 区切り。
    pub path: String,
    pub change: Change,
    /// 名前を変えたのなら、元のパス。
    pub from: Option<String>,
}

/// `git status --porcelain=v2 --branch -z` の結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// 今のコミット。まだ 1 つも無ければ `None`。
    pub commit: Option<String>,
    /// 今のブランチ。どのブランチでもなければ `None`。
    pub branch: Option<String>,
    /// 追っているブランチ。
    pub upstream: Option<String>,
    /// まだ送っていないコミットと、まだ取り込んでいないコミットの数。
    pub ahead: usize,
    pub behind: usize,
    /// パスの順。
    pub entries: Vec<Entry>,
}

impl Status {
    pub fn parse(output: &str) -> Self {
        let mut status = Self::default();
        let mut records = output.split('\0').filter(|r| !r.is_empty());
        while let Some(record) = records.next() {
            let Some((kind, rest)) = record.split_once(' ') else { continue };
            // 空白で区切った欄が決まった数だけ続き、残りがパス
            let path = |fields: usize| rest.splitn(fields + 1, ' ').nth(fields).map(str::to_owned);
            let mut from = None;
            let found = match kind {
                "#" => {
                    status.header(rest);
                    continue;
                }
                "1" => path(7).map(|p| (p, Self::ordinary(rest))),
                "2" => {
                    // 元の名前は、次の記録として続く
                    let source = records.next().map(str::to_owned);
                    // 写しなら、元のファイルはそのままある
                    let is_copy = rest.split(' ').nth(7).is_some_and(|score| score.starts_with('C'));
                    from = source.filter(|_| !is_copy);
                    let change = match rest.chars().nth(1) {
                        // 名前を変えた後で、消した
                        Some('D') => Change::Deleted,
                        _ if is_copy => Change::Added,
                        _ => Change::Renamed,
                    };
                    path(8).map(|p| (p, change))
                }
                "u" => path(9).map(|p| (p, Change::Conflicted)),
                "?" => Some((rest.to_owned(), Change::Untracked)),
                _ => None,
            };
            status.entries.extend(found.map(|(path, change)| Entry { path, change, from }));
        }
        status.entries.sort_by(|a, b| a.path.cmp(&b.path));
        status
    }

    fn header(&mut self, line: &str) {
        let Some((name, value)) = line.split_once(' ') else { return };
        match name {
            "branch.oid" => self.commit = Some(value.to_owned()).filter(|c| c != "(initial)"),
            "branch.head" => self.branch = Some(value.to_owned()).filter(|b| b != "(detached)"),
            "branch.upstream" => self.upstream = Some(value.into()),
            "branch.ab" => {
                let mut counts =
                    value.split(' ').map(|n| n.trim_start_matches(['+', '-']).parse().unwrap_or(0));
                (self.ahead, self.behind) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
            }
            _ => {}
        }
    }

    /// 索引と作業ツリーの 2 文字を、1 つにまとめる。作業ツリーの側を優先する。
    fn ordinary(fields: &str) -> Change {
        let mut both = fields.chars().take(2);
        let (index, tree) = (both.next().unwrap_or('.'), both.next().unwrap_or('.'));
        match (index, tree) {
            (_, 'D') => Change::Deleted,
            ('A', _) => Change::Added,
            (index, '.') => Change::of(index),
            (_, tree) => Change::of(tree),
        }
    }
}
