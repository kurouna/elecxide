//! よく使われるエージェント。設定に書かなくても、名前で選べる。

use std::borrow::Cow;

/// つなぎ方。違う約束で話すものを足すときは、ここに 1 つ足し、`host` でそのつなぎ役を選ぶ。編集器は中を見ない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    /// プログラムを起こし、Agent Client Protocol で話す。
    Acp { line: Cow<'static, str> },
}

impl Connection {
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
}

const fn preset(name: &'static str, line: &'static str) -> Preset {
    Preset { name, connection: Connection::Acp { line: Cow::Borrowed(line) } }
}

/// 起動する行は <https://github.com/agentclientprotocol/registry> にあるもの。`npx` は、初めてのときに取り寄せる。
pub const PRESETS: &[Preset] = &[
    preset("Claude", "npx -y @agentclientprotocol/claude-agent-acp"),
    preset("Codex", "npx -y @agentclientprotocol/codex-acp"),
    preset("Gemini", "npx -y @google/gemini-cli --acp"),
    preset("Copilot", "npx -y @github/copilot-language-server --acp"),
    preset("OpenCode", "opencode acp"),
];
