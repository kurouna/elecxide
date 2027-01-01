//! git に頼むことと、そのための引数。

use constants::git::DIFF_CONTEXT;

use crate::log::{ID_FORMAT, LOG_FORMAT};

/// 作業ツリーのいちばん上で行うこと。パスはそこからの、`/` 区切りのもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    /// `Status::parse` で読む。
    Status,
    /// `commits` で読む。
    Log {
        count: usize,
        /// まだ送っていないコミットがあるので、それを見分ける。
        has_unsent: bool,
    },
    /// コミットで変わったファイル。`file_changes` で読む。
    Files {
        commit: String,
    },
    /// 1 つのファイルの差分。`commit` が無ければ、作業ツリーと最後のコミットの間。
    Diff {
        commit: Option<String>,
        path: String,
        is_new: bool,
    },
    /// その時のファイルの中身。
    Show {
        revision: String,
        path: String,
    },
    /// すべての変更を記録する。
    Commit {
        message: String,
    },
    /// 今のブランチを送る。`publish` は、送り先の決まっていないブランチの名前。
    Push {
        publish: Option<String>,
    },
    Pull,
    /// 最後のコミットの中身に戻す。
    Restore {
        path: String,
    },
    /// 記録する予定から外す。ファイルは残す。`from` は、名前を変える前のもの。それは元に戻す。
    Forget {
        path: String,
        from: Option<String>,
    },
    /// 最後のコミットに、軽いタグを付ける。
    Tag {
        name: String,
    },
    PushTags,
}

/// git を 1 回動かす分。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub args: Vec<String>,
    /// 標準入力に渡すもの。
    pub input: Option<String>,
    /// 違いを見つけたときも、失敗の印を返す。
    pub tells_differences: bool,
}

/// 記号を特別扱いさせない。
fn exact(path: &str) -> String {
    format!(":(top,literal){path}")
}

fn step<S: Into<String>>(args: impl IntoIterator<Item = S>) -> Step {
    Step { args: args.into_iter().map(Into::into).collect(), input: None, tells_differences: false }
}

fn restore(path: &str) -> Step {
    step(["restore", "--source=HEAD", "--staged", "--worktree", "--", &exact(path)])
}

impl Operation {
    /// 順に動かす。途中で失敗したら、そこでやめる。
    pub fn steps(&self) -> Vec<Step> {
        match self {
            Self::Status => {
                vec![step(["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"])]
            }
            Self::Log { count, has_unsent } => {
                let count = format!("-n{count}");
                let unsent = || {
                    step([
                        "log",
                        &count,
                        &format!("--format={ID_FORMAT}"),
                        "HEAD",
                        "--not",
                        "@{upstream}",
                        "--",
                    ])
                };
                let all = step(["log", &count, &format!("--format={LOG_FORMAT}")]);
                has_unsent.then(unsent).into_iter().chain([all]).collect()
            }
            Self::Files { commit } => vec![step([
                "show",
                "--format=",
                "--name-status",
                "-z",
                "-M",
                "-m",
                "--first-parent",
                "--end-of-options",
                commit,
                "--",
            ])],
            Self::Diff { commit: Some(commit), path, .. } => vec![step([
                "show",
                "--format=",
                "-m",
                "--first-parent",
                "--no-color",
                &format!("-U{DIFF_CONTEXT}"),
                "--end-of-options",
                commit,
                "--",
                &exact(path),
            ])],
            Self::Diff { commit: None, path, is_new: true, .. } => {
                // `-` という名前のファイルを、標準入力と読ませない
                let args = ["diff", "--no-color", "--no-index", "--", "/dev/null", &format!("./{path}")];
                vec![Step { tells_differences: true, ..step(args) }]
            }
            Self::Diff { commit: None, path, .. } => {
                vec![step(["diff", "--no-color", &format!("-U{DIFF_CONTEXT}"), "HEAD", "--", &exact(path)])]
            }
            Self::Show { revision, path } => {
                vec![step(["show", "--end-of-options", &format!("{revision}:{path}")])]
            }
            Self::Commit { message } => {
                vec![
                    step(["add", "-A"]),
                    Step { input: Some(message.clone()), ..step(["commit", "-F", "-"]) },
                ]
            }
            Self::Push { publish: None } => vec![step(["push"])],
            Self::Push { publish: Some(branch) } => {
                vec![step(["push", "-u", "origin", &format!("refs/heads/{branch}:refs/heads/{branch}")])]
            }
            Self::Pull => vec![step(["pull", "--no-edit"])],
            Self::Restore { path } => vec![restore(path)],
            Self::Forget { path, from } => {
                let forget = step(["rm", "--cached", "--force", "--quiet", "--", &exact(path)]);
                // 元の名前で別のファイルを作っていれば、`checkout-index` は上書きせずに失敗する
                let back = from.iter().flat_map(|from| {
                    [
                        step(["restore", "--source=HEAD", "--staged", "--", &exact(from)]),
                        step(["checkout-index", "--", from]),
                    ]
                });
                std::iter::once(forget).chain(back).collect()
            }
            Self::Tag { name } => vec![step(["tag", "--", name])],
            Self::PushTags => vec![step(["push", "--tags"])],
        }
    }

    /// 保管庫を変えないか。変えるものは、信頼した保管庫でだけ行う。
    pub fn is_read(&self) -> bool {
        matches!(
            self,
            Self::Status | Self::Log { .. } | Self::Files { .. } | Self::Diff { .. } | Self::Show { .. }
        )
    }
}

/// 失敗したときの出力から、1 行で伝えるもの。
pub fn reason(stderr: &str) -> String {
    let lines = || stderr.lines().map(str::trim).filter(|l| !l.is_empty());
    let marks = ["fatal:", "error:", "! [", "CONFLICT"];
    let told = lines().find(|l| marks.iter().any(|m| l.starts_with(m)));
    told.or(lines().next()).unwrap_or("git failed without saying why").to_owned()
}

/// `Operation::Show` の断られた訳が、そのコミットにそのファイルが無いことか。コミットがまだ 1 つも無いときも。
pub fn is_missing(reason: &str) -> bool {
    ["does not exist in '", "but not in '", "invalid object name 'HEAD'"]
        .iter()
        .any(|why| reason.contains(why))
}
