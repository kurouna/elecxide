use std::fmt;

use constants::git::{LABEL_CHARS, SHORT_ID_CHARS};

/// 作業ツリーが今いる所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    Branch(String),
    /// どのブランチでもない所。コミットの番号の頭。
    Detached(String),
}

impl Head {
    /// `.git/HEAD` の中身から。読めない形なら `None`。
    pub fn parse(content: &str) -> Option<Self> {
        let line = content.trim();
        if let Some(name) = line.strip_prefix("ref:").map(str::trim_start) {
            let name = name.strip_prefix("refs/heads/")?;
            // `.` で始まる名前は、別の形式の保管庫が置く目印
            let is_name = !name.is_empty() && !name.starts_with('.') && !name.contains(char::is_whitespace);
            return is_name.then(|| Self::Branch(name.into()));
        }
        let is_id = matches!(line.len(), 40 | 64) && line.bytes().all(|b| b.is_ascii_hexdigit());
        is_id.then(|| Self::Detached(line[..SHORT_ID_CHARS].to_ascii_lowercase()))
    }
}

/// 見せる名前。長ければ終わりを省く。
impl fmt::Display for Head {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Branch(name) if name.chars().count() > LABEL_CHARS => {
                write!(f, "{}…", name.chars().take(LABEL_CHARS - 1).collect::<String>())
            }
            Self::Branch(name) => f.write_str(name),
            Self::Detached(id) => write!(f, "HEAD@{id}"),
        }
    }
}

/// サブモジュールや作業ツリーの `.git` ファイルに書いてある、本当の置き場所。
pub fn gitdir(content: &str) -> Option<&str> {
    let path = content.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    (!path.is_empty()).then_some(path)
}
