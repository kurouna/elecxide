//! よく使われるエージェント。設定に書かなくても、名前で選べる。

/// 名前と、起動する行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: &'static str,
    pub line: &'static str,
}

const fn preset(name: &'static str, line: &'static str) -> Preset {
    Preset { name, line }
}

/// 起動する行は <https://github.com/agentclientprotocol/registry> にあるもの。`npx` は、初めてのときに取り寄せる。
pub const PRESETS: &[Preset] = &[
    preset("Claude", "npx -y @agentclientprotocol/claude-agent-acp"),
    preset("Codex", "npx -y @agentclientprotocol/codex-acp"),
    preset("Gemini", "npx -y @google/gemini-cli --acp"),
    preset("Copilot", "npx -y @github/copilot-language-server --acp"),
    preset("OpenCode", "opencode acp"),
];
