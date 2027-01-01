//! 尋ねるコマンドのすべてに、変換を通すかどうかの約束を確かめる。足したコマンドも、ここで必ず見る。
//!
//! 元: elecxzy の `imeDisabled` (`keybinds/{CalcCommands,FontCommands,AutoSaveCommands}.test.ts`、`utils/minibufferUtils.test.ts`)

use testkit::Harness;

/// 日本語を答えうる問い。ここに無いものは、変換を通さずに打つ。
const WORDS: &[&str] = &[
    "add-folder-to-workspace",
    // 名前は、設定 `agentServers` で付けられる
    "agent-select",
    "agy-cli",
    "align-regexp",
    "antigravity-cli",
    "apropos-command",
    "claude-cli",
    "codex-cli",
    "consult-line",
    "diff",
    "diff-buffers",
    "dired",
    "find-file",
    "find-file-other-window",
    "find-file-read-only",
    "flush-lines",
    "grep",
    "insert-buffer",
    "insert-file",
    "keep-lines",
    "kill-buffer",
    "mozc-user-dict-add",
    "mozc-user-dict-import",
    "navigate-url",
    "occur",
    "open-workspace",
    "project-find-file",
    "query-replace",
    "query-replace-regexp",
    "recentf-open-files",
    "rename-visited-file",
    "replace-string",
    "replace-string-buffer",
    "replace-string-region",
    "rgrep",
    "set-agent",
    "set-agent-servers",
    "set-agent-trusted-folders",
    "set-antigravity-cli-command",
    "set-claude-cli-command",
    "set-codex-cli-command",
    "set-current-directory",
    "set-default-font",
    "set-display-datetime-format",
    "set-font",
    "set-git-trusted-repositories",
    "set-mozc-helper-path",
    "set-mozc-profile-dir",
    "settings-filter",
    "shell-command",
    "shell-command-on-region",
    "string-rectangle",
    "switch-to-buffer",
    "switch-to-buffer-other-window",
    "tree-new-file",
    "tree-new-folder",
    "write-file",
    "zap-to-char",
    "zap-up-to-char",
];

#[test]
fn only_words_are_typed_through_conversion() {
    let names: Vec<_> = Harness::default().editor.commands().iter().map(|c| c.name).collect();
    let mut found = Vec::new();
    for name in names {
        let mut h = Harness::new("a 1\n¦2 b|\n");
        h.command(name);
        if h.editor.prompt().is_some() && h.editor.accepts_text() {
            found.push(name);
        }
    }
    assert_eq!(found, WORDS);
}
