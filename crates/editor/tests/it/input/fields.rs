//! 尋ねるコマンドのすべてに、変換を通すかどうかの約束を確かめる。足したコマンドも、ここで必ず見る。
//!
//! 元: elecxzy の `imeDisabled` (`keybinds/{CalcCommands,FontCommands,AutoSaveCommands}.test.ts`、`utils/minibufferUtils.test.ts`)

use editor::Bottom;
use testkit::Harness;

/// 日本語を答えうる問い。ここに無いものは、変換を通さずに打つ。
const WORDS: &[&str] = &[
    "add-folder-to-workspace",
    // 題は、会話の中身から付く
    "agent-open-past-conversation",
    "agent-pick-command",
    "agent-pick-file",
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

/// 欄の中身と、並んでいる候補。
fn field(h: &Harness) -> Option<(String, Vec<String>)> {
    let Bottom::Prompt { input, popup, .. } = h.frame().bottom else { return None };
    Some((input.text, popup.items.iter().map(ToString::to_string).collect()))
}

/// Tab が入れるのは、見えている候補の文字だけ。中で使っている値は入れない。落ちもせず、欄も閉じない。
#[test]
fn tab_writes_only_what_is_shown() {
    let names: Vec<_> = Harness::default().editor.commands().iter().map(|c| c.name).collect();
    let mut wrote = 0;
    for name in names {
        for typed in ["", "a", "b", "1", "*", "te"] {
            let mut h = Harness::new("a 1\n¦2 b|\n");
            h.write("sub/text.txt", "");
            h.command(name);
            let Some((initial, _)) = field(&h).filter(|_| h.editor.prompt().is_some()) else { break };
            if !typed.is_empty() {
                h.type_text(typed);
            }
            let Some((before, shown)) = field(&h) else { continue };
            h.keys("Tab");
            let (after, _) = field(&h).unwrap_or_else(|| panic!("{name} {typed:?}: 閉じた"));
            if after == before {
                continue;
            }
            wrote += 1;
            let last =
                after.trim_end_matches(['/', '\\', ' ']).rsplit(['/', '\\', ',']).next().unwrap_or_default();
            let last = last.trim().to_lowercase();
            assert!(
                shown.iter().any(|item| item.to_lowercase().contains(&last)),
                "{name} {typed:?} ({initial:?}): {before:?} → {after:?}、候補 {shown:?}"
            );
        }
    }
    assert!(wrote > 30, "確かめたことになっていない: {wrote}");
}

/// 名前がどれだけ長くても、答え方は切れずに見える。
#[test]
fn the_keys_of_a_question_are_always_shown() {
    let mut h = Harness::new("|");
    for name in 0..40 {
        h.open(&format!("とても長い名前のファイル {name}.txt"), "|a");
        h.type_text("b");
    }
    for (command, keys) in [
        ("save-some-buffers", " (y or n) "),
        ("save-buffers-kill-emacs", " (y: save, n: discard, C-g: stay) "),
        ("kill-buffer", " (y or n) "),
    ] {
        h.command(command);
        if command == "kill-buffer" {
            h.keys("Enter");
        }
        let editor::Bottom::Prompt { label, .. } = h.frame().bottom else { panic!("{command}: no question") };
        assert!(label.ends_with(keys) && label.contains('…'), "{command}: {label}");
        h.keys("C-g");
    }
}

#[test]
fn a_question_is_cut_before_its_keys() {
    let host = testkit::FakeHost::default();
    let of = |s: &str, like: &str| {
        editor::fit_question(s, editor::TextMeasure::width(&host, like), &host).into_owned()
    };
    let question = "Delete (a) bcdefgh? (y or n) ";
    assert_eq!(of(question, question), question);
    assert_eq!(of(question, "Delete (a)… (y or n) "), "Delete (a)… (y or n) ");
    assert_eq!(of(question, "(y o"), "De…", "答え方も入らなければ、ふつうに切る");
    assert_eq!(of("No difference (n / p to move)", "No diff…"), "No diff…", "知らせは、ふつうに切る");
}
