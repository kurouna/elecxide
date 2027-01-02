//! よく使われるエージェント。設定に書かなくても、名前で選べる。

use std::borrow::Cow;

/// つなぎ方。違う約束で話すものを足すときは、ここに 1 つ足し、`host` でそのつなぎ役を選ぶ。編集器は中を見ない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    /// プログラムを起こし、Agent Client Protocol で話す。
    Acp { line: Cow<'static, str> },
}

impl Connection {
    /// 使う人が設定に書いた、起こす行。
    pub fn of_line(line: &str) -> Self {
        Self::Acp { line: line.to_owned().into() }
    }

    /// 使う人に見せる、何をするか。
    pub fn about(&self) -> &str {
        match self {
            Self::Acp { line } => line,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: &'static str,
    pub connection: Connection,
    /// 手元の端末でサインインする行。相手がサインインの方法を教えてこないときに見せる。
    /// 公式の文書にあるものだけで、無ければ、文で伝える。
    pub sign_in: Option<&'static str>,
}

const fn preset(name: &'static str, line: &'static str, sign_in: Option<&'static str>) -> Preset {
    Preset { name, connection: Connection::Acp { line: Cow::Borrowed(line) }, sign_in }
}

/// この相手に、手元の端末でサインインする行。使う人が足したか、起動する行を替えた相手のことは分からない。
pub fn sign_in_line(connection: &Connection) -> Option<&'static str> {
    PRESETS.iter().find(|preset| preset.connection == *connection)?.sign_in
}

/// 起動する行は <https://github.com/agentclientprotocol/registry> にあるもの。`npx` は、初めてのときに取り寄せる。
pub const PRESETS: &[Preset] = &[
    preset("Claude", "npx -y @agentclientprotocol/claude-agent-acp", Some("claude auth login")),
    preset("Codex", "npx -y @agentclientprotocol/codex-acp", Some("codex login")),
    preset("Gemini", "npx -y @google/gemini-cli --acp", None),
    preset("Copilot", "npx -y @github/copilot-language-server --acp", None),
    preset("OpenCode", "opencode acp", None),
];
