//! 元: elecxzy `utils/{minibufferCandidateUtils,commandFilter,minibufferEditUtils}.test.ts`、`hooks/useMinibuffer.dom.test.ts`

use editor::{
    Action, Bottom, Effect, Input, Jump, Pick, Popup, common_prefix, filter_candidates, jump,
    resolve_candidate,
};
use proptest::prelude::*;
use serde_json::json;
use testkit::{Harness, SIZES, root};

const COMMANDS: &[&str] = &["find-file", "find-file-read-only", "kill-buffer", "write-file"];

fn popup(h: &Harness) -> Popup {
    match h.frame().bottom {
        Bottom::Prompt { popup, .. } => *popup,
        Bottom::Echo(e) => panic!("not prompting: {e}"),
    }
}

fn input(h: &Harness) -> String {
    h.editor.prompt().expect("prompt").1
}

#[test]
fn filtering_by_words_in_any_order() {
    let f = |s| filter_candidates(COMMANDS.iter().copied(), s);
    assert_eq!(f(""), COMMANDS);
    assert_eq!(f("file fi"), ["find-file", "find-file-read-only", "write-file"]);
    assert_eq!(f("FILE write"), ["write-file"]);
    assert_eq!(filter_candidates(["abc-x", "x-abc"], "x"), ["x-abc", "abc-x"]);
    assert_eq!(f("zzz"), [""; 0]);
}

#[test]
fn completing_the_common_part() {
    assert_eq!(common_prefix(&["find-file", "find-file-read-only"], "fi").as_deref(), Some("find-file"));
    assert_eq!(common_prefix(&["find-file", "find-file-read-only"], "find-file"), None);
    assert_eq!(common_prefix(&["Desktop", "Documents"], "d"), None);
    assert_eq!(common_prefix(&["日本語", "日本酒"], "日").as_deref(), Some("日本"));
    assert_eq!(common_prefix(&["only"], "x").as_deref(), Some("only"));
    assert_eq!(common_prefix(&[], "x"), None);
}

#[test]
fn deciding_on_one_candidate() {
    let r = |s| resolve_candidate(COMMANDS.iter().copied(), s);
    assert_eq!(r("find-file"), Ok("find-file"), "ちょうど同じ名前なら、より長い候補があってもそれ");
    assert_eq!(r("kill"), Ok("kill-buffer"));
    assert_eq!(r("file"), Err("[Not unique]"));
    assert_eq!(r("zzz"), Err("[No match]"));
}

#[test]
fn running_a_command_by_name() {
    let mut h = Harness::new("ab|c");
    h.keys("M-x").type_text("beg buf").keys("Enter");
    assert_eq!(h.state(), "|abc");
    // 受け付けられなければ、開いたまま理由を出す
    h.keys("M-x").type_text("zzz").keys("Enter");
    assert!(matches!(h.frame().bottom, Bottom::Prompt { notice: Some(n), .. } if n == "[No match]"));
    h.keys("C-g");
    assert_eq!((h.message(), h.editor.prompt()), ("Quit", None));
}

#[test]
fn an_argument_passes_through_m_x() {
    let mut h = Harness::new("|abcdef");
    h.keys("C-u 3 M-x").type_text("forward-char").keys("Enter");
    assert_eq!(h.state(), "abc|def");
}

#[test]
fn editing_commands_work_in_the_field() {
    let mut h = Harness::new("|x");
    h.keys("M-x").type_text("foo bar").keys("M-Backspace");
    assert_eq!(input(&h), "foo ");
    h.keys("C-a C-k C-y C-y");
    assert_eq!(input(&h), "foo foo ");
    h.keys("C-/");
    assert_eq!(input(&h), "foo ");
    h.keys("C-x 2");
    assert_eq!(h.frame().windows.len(), 1, "画面の分割はミニバッファでは使えない");
    assert_eq!(h.text(), "x");
}

#[test]
fn choosing_with_the_arrows() {
    let mut h = Harness::new("ab|");
    h.keys("M-x").type_text("beginning-of").keys("C-n");
    assert_eq!(popup(&h).items, ["beginning-of-buffer", "beginning-of-line"]);
    assert_eq!(popup(&h).selected, Some(0));
    h.keys("C-n C-n");
    assert_eq!(popup(&h).selected, Some(0));
    h.keys("C-p Enter");
    assert_eq!(h.state(), "|ab");
}

#[test]
fn tab_completes_then_cycles() {
    let mut h = Harness::new("|");
    h.keys("M-x").type_text("beginn").keys("Tab");
    assert_eq!(input(&h), "beginning-of-");
    h.keys("Tab Tab");
    assert_eq!(popup(&h).selected, Some(1));
}

#[test]
fn history() {
    let mut h = Harness::new("|a\nb\nc");
    h.keys("M-g g 2 Enter M-g g 3 Enter M-g g M-p");
    assert_eq!(input(&h), "3");
    h.keys("M-p");
    assert_eq!(input(&h), "2");
    h.keys("M-n Enter");
    assert_eq!(h.state(), "a\nb\n|c");
}

/// 履歴を見て回っても、打ちかけは失われない。
#[test]
fn what_was_typed_comes_back() {
    let mut h = Harness::new("|a\nb\nc");
    h.keys("M-g g 2 Enter M-g g 3 Enter M-g g 1 0 M-p M-p M-n M-n");
    assert_eq!(input(&h), "10");
    h.keys("M-n");
    assert_eq!(h.message(), "End of history; no next item");
}

#[test]
fn walking_through_folders() {
    let mut h = Harness::new("|");
    h.write("sub/one.txt", "1");
    h.write("sub/two.txt", "2");
    h.keys("C-x C-f").type_text("su").keys("Tab");
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(input(&h), format!("{}{sep}sub{sep}", root().display()));
    assert_eq!(popup(&h).items, ["one.txt", "two.txt"]);
    h.keys("C-n C-n Enter");
    assert_eq!(h.text(), "2");
}

/// `old` の続きに `typed` を打った後の入力。始め直さなければ `None`。
fn restarted(old: &str, typed: &str, is_windows: bool) -> Option<String> {
    let new = format!("{old}{typed}");
    jump(&new, old.len()..new.len(), is_windows).map(|Jump { kept, head }| head + &new[kept])
}

/// 入っているフォルダを消さなくても、別の所のパスを打てる。
#[test]
fn a_path_starts_over_where_a_root_is_typed() {
    for (old, typed, new) in [
        ("/home/me/", "/", "/"),
        ("/home/me/", "/tmp/big.txt", "/tmp/big.txt"),
        // 貼ったものだけで行き先が決まるなら、そのまま
        ("/home/me/", "/a//b", "/a//b"),
        ("/home/me/", "~/a//b", "~/a//b"),
        ("/home/me/", "~//etc", "~//etc"),
        ("/home/me/", " /a b/c", "/a b/c"),
        ("/home/me/", "//a//b", "/b"),
        ("/home/me", "/a//b", "/b"),
        ("/", "/tmp", "/tmp"),
        ("/home/me/", "~/x", "~/x"),
        ("/home/me", "/~/", "~/"),
        ("/日本/", "/語", "/語"),
    ] {
        assert_eq!(restarted(old, typed, false).as_deref(), Some(new), "{old} + {typed}");
    }
    for (old, typed, new) in [
        (r"C:\work\", r"D:\x", r"D:\x"),
        (r"C:\work\", "d:/", "d:/"),
        (r"C:\work\", r"\tmp", r"C:\tmp"),
        (r"C:\work\", "/tmp/a", r"C:\tmp/a"),
        (r"C:\", r"\", r"C:\"),
        (r"C:\work\", r"~\x", r"~\x"),
        (r"\\host\share\", r"C:\x", r"C:\x"),
        (r"~\", r"\x", r"\x"),
        // 貼ったものだけで行き先が決まるなら、そのまま
        (r"C:\work\", r"D:\a\\b", r"D:\a\\b"),
        (r"C:\work\", r"D:\\a\\b.txt", r"D:\\a\\b.txt"),
        (r"C:\work\", r"  \\host\share\x", r"\\host\share\x"),
        (r"C:\work\", "\"D:\\x\"", "D:\\x"),
        (r"C:\work\", "\"\\\\host\\x\" ", "\\\\host\\x"),
        ("", "\"D:\\a b\\x\"", "D:\\a b\\x"),
        (r"C:\work\", r"~\a\\b", r"~\a\\b"),
        ("", r" \\host\share\x", r"\\host\share\x"),
        // ファイル名まで入っている所
        (r"C:\work\a.txt", r"D:\x", r"D:\x"),
        // ネットワークの上のパスは、まとめて貼ったもの
        (r"C:\work\", r"\\host\share\x", r"\\host\share\x"),
        (r"C:\work\", "//host/share", "//host/share"),
        (r"C:\work\", r"\\?\C:\x", r"\\?\C:\x"),
        (r"\\host\share\", r"\\other\x", r"\\other\x"),
        (r"C:\work\", r"\\", r"C:\"),
    ] {
        assert_eq!(restarted(old, typed, true).as_deref(), Some(new), "{old} + {typed}");
    }
}

#[test]
fn an_ordinary_path_goes_on() {
    for (old, typed) in [
        ("/home/me/", "a/b"),
        ("/home/me/", "~a/"),
        ("/home/me/a~", "/b"),
        ("/home/me", "/a/b"),
        ("/home/me/a", "~/b"),
        ("", "/a//b"),
        ("/home/me/", "\"/a\""),
        ("/home/me/", "~"),
        ("/a/", "C:/x"),
    ] {
        assert_eq!(restarted(old, typed, false), None, "{old} + {typed}");
    }
    for (old, typed) in [
        ("", r"\\host\share\x"),
        (r"\\host\share\", r"\x"),
        ("", r"\\?\C:\x"),
        ("", "C:\\a"),
        ("", r"C:\\Users\\me\\x.txt"),
        (r"C:\work\", "~$a.docx"),
        (r"C:\work\", "a:b"),
    ] {
        assert_eq!(restarted(old, typed, true), None, "{old} + {typed}");
    }
}

/// 途中を書き直しているときの `//` では、打っていない所まで消さない。
#[test]
fn only_what_was_just_typed_starts_over() {
    for (path, typed) in [
        (r"C:\a\\c", 4..5),
        (r"C:\a\\cX", 7..8),
        (r"C:\a\\x", 6..7),
        (r"C:\aY\\c", 4..5),
        (r"C:\a\\", 6..6),
        ("", 0..0),
    ] {
        assert_eq!(jump(path, typed.clone(), true), None, "{path} {typed:?}");
    }
}

proptest! {
    /// どこで問われても、打ったとおりのパスになる。1 文字ずつでも、貼り付けても同じ。
    #[test]
    fn a_full_path_can_be_typed_after_any_folder(
        folder in "[/\\\\]?([a-z~あ:]{1,3}[/\\\\]){0,3}", root in r"[A-Z]:\\|\\\\host\\", names in prop::collection::vec("[a-zあ.]{1,3}", 1..4),
    ) {
        for is_windows in [false, true] {
            let sep = if is_windows { "\\" } else { "/" };
            let path = if is_windows { root.as_str() } else { sep }.to_owned() + &names.join(sep);
            let folder = format!("{folder}x{sep}");
            prop_assert_eq!(restarted(&folder, &path, is_windows), Some(path.clone()), "{}", folder);
            if path.starts_with(r"\\") {
                continue; // 1 文字目が、そのドライブの根と見分けられない
            }
            let mut input = folder;
            for c in path.chars() {
                input = restarted(&input, &c.to_string(), is_windows).unwrap_or(format!("{input}{c}"));
            }
            prop_assert_eq!(input, path);
        }
    }

    #[test]
    fn any_input_is_safe(old in r#"[a~:/\\あC" ]{0,8}"#, typed in r#"[a~:/\\あC" ]{0,6}"#) {
        let new = format!("{old}{typed}");
        for is_windows in [false, true] {
            if let Some(Jump { kept, .. }) = jump(&new, old.len()..new.len(), is_windows) {
                prop_assert!(new.get(kept).is_some(), "{new}");
            }
        }
    }
}

/// 案内のとおりに開いた後、入っているフォルダの続きに、ほかの所のパスを打つ。
#[test]
fn a_file_elsewhere_is_opened_without_clearing_the_field() {
    let sep = std::path::MAIN_SEPARATOR;
    let place = root().with_file_name("elsewhere");
    let mut h = Harness::new("|");
    h.write(&place.join("big.txt").to_string_lossy(), "found");
    let full = place.join("big.txt").to_string_lossy().into_owned();
    h.keys("C-x C-f").type_text(&full);
    assert_eq!(input(&h), full);
    assert_eq!(popup(&h).items, ["big.txt"], "候補も、始め直した所のもの");
    h.keys("Enter");
    assert_eq!(h.text(), "found");

    // 消えたフォルダは、undo で戻る。戻しただけでは、また始め直さない
    let mut h = Harness::new("|");
    let folder = format!("{}{sep}", root().display());
    h.keys("C-x C-f").type_text(&sep.to_string());
    assert_ne!(input(&h), folder);
    h.keys("C-/");
    assert_eq!(input(&h), folder);
    h.type_text("abc");
    assert_eq!(input(&h), format!("{folder}abc"));
    h.keys("C-/");
    assert_eq!(input(&h), folder, "ふつうに打ったものは、続けて打った分がまとまる");

    let mut h = Harness::new("|");
    h.keys("C-x C-f").type_text(&format!("~{sep}notes.txt"));
    assert_eq!(input(&h), format!("~{sep}notes.txt"));

    // パスでないものは、打ったまま
    h.keys("C-g M-x").type_text("a//b");
    assert_eq!(input(&h), "a//b");
}

/// 打っても貼ってもいないものでは、始め直さない。使う人の入れたものが、知らないうちに消えてしまう。
#[test]
fn only_typing_and_pasting_start_over() {
    let sep = std::path::MAIN_SEPARATOR;
    let folder = format!("{}{sep}", root().display());
    // 消して残ったものと、それを戻したもの
    let mut h = Harness::new("|");
    h.keys("C-x C-f").type_text(&format!("a{sep}b{sep}")).keys("C-b Backspace");
    let left = format!("{folder}a{sep}{sep}");
    assert_eq!(input(&h), left);
    h.keys("C-a C-k C-/");
    assert_eq!(input(&h), left);
    // 候補から選んだ、`~` という名前のフォルダ
    let mut h = Harness::new("|");
    h.write("~/x.txt", "found");
    h.keys("C-x C-f").type_text("~").keys("Tab");
    assert_eq!(input(&h), format!("{folder}~{sep}"));
    h.type_text("x.txt").keys("Enter");
    assert_eq!(h.text(), "found");
}

/// ドライブも、`undo` と `redo` で行き来できる。
#[cfg(windows)]
#[test]
fn a_drive_can_be_undone() {
    let mut h = Harness::new("|");
    let folder = format!("{}\\", root().display());
    h.keys("C-x C-f").type_text("D:\\");
    assert_eq!(input(&h), "D:\\");
    h.keys("C-/");
    assert_eq!(input(&h), format!("{folder}D:"));
    h.command("redo");
    assert_eq!(input(&h), "D:\\");
}

/// 貼ったものを `M-y` で入れ替えても、元のフォルダが残り、入れ替えたものからも始め直せる。
#[test]
fn a_pasted_path_can_be_replaced() {
    let sep = std::path::MAIN_SEPARATOR;
    let folder = format!("{}{sep}", root().display());
    let place = root().with_file_name("elsewhere").join("a").to_string_lossy().into_owned();
    let mut h = Harness::new(&format!("|foo\n{place}"));
    h.keys("C-k C-n C-a C-k C-x C-f C-y");
    assert_eq!(input(&h), place);
    h.keys("M-y");
    assert_eq!(input(&h), format!("{folder}foo"));
    h.keys("M-y");
    assert_eq!(input(&h), place);
    h.keys("C-/");
    assert_eq!(input(&h), folder, "貼る前に、1 回で戻る");
}

/// エクスプローラーの「パスのコピー」は、引用符で囲む。
#[cfg(windows)]
#[test]
fn a_quoted_path_is_opened() {
    let mut h = Harness::new("|");
    let place = root().with_file_name("elsewhere").join("m.txt").to_string_lossy().into_owned();
    h.write(&place, "found");
    h.keys("C-x C-f").type_text(&format!("\"{place}\"")).keys("Enter");
    assert_eq!(h.text(), "found");
    // 囲んであっても、ほかの PC には触らない
    let mut h = Harness::new("|\"\\\\host\\share\"");
    h.keys("C-k").command("dired").keys("C-y Enter");
    assert_eq!(input(&h), r"\\host\share");
    let editor::Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("prompt") };
    assert_eq!(notice.as_deref(), Some("Network folders are not listed"));
    assert_eq!(h.shares, [""; 0]);
}

/// マクロでも、打ったときと同じになる。
#[test]
fn a_macro_starts_over_too() {
    let mut h = Harness::new("|");
    let place = root().with_file_name("elsewhere").join("m.txt").to_string_lossy().into_owned();
    h.write(&place, "found");
    h.keys("C-x ( C-x C-f").type_text(&place).keys("Enter C-x ) C-x b").type_text("test.txt").keys("Enter");
    assert_eq!(h.text(), "");
    h.keys("C-x e");
    assert_eq!(h.text(), "found");
}

/// 前に使ったコマンドは、名前の途中にしか当たらなくても、先に出る。
#[test]
fn commands_used_lately_come_first() {
    let mut h = Harness::new("a|");
    let items = |h: &mut Harness| {
        h.keys("M-x").type_text("git");
        let items = popup(h).items;
        h.keys("C-g");
        items
    };
    let before = items(&mut h);
    assert_eq!(before[0], "git-stop");
    for command in ["set-show-git-branch", "toggle-git-sidebar"] {
        h.keys("M-x").type_text(command).keys("Enter C-g");
    }
    let mut after = items(&mut h);
    assert_eq!(after[..3], ["toggle-git-sidebar", "set-show-git-branch", "git-stop"]);
    after.sort();
    let mut before = before;
    before.sort();
    assert_eq!(after, before, "増えも減りもしない");

    // 調べただけのものは、使ったことにしない。同じものを続けて使っても、書き直さない
    let kept = |h: &Harness| {
        h.effects.iter().filter(|e| matches!(e, Effect::Remember { key: "recentCommands", .. })).count()
    };
    h.keys("M-x").type_text("where-is").keys("Enter").type_text("git-stop").keys("Enter");
    assert_eq!(items(&mut h)[..2], ["toggle-git-sidebar", "set-show-git-branch"]);
    let count = kept(&h);
    h.keys("M-x").type_text("where-is").keys("Enter").type_text("git-stop").keys("Enter");
    assert_eq!(kept(&h), count);
    h.keys("C-x ( M-x").type_text("forward-char").keys("Enter M-x").type_text("backward-char");
    h.keys("Enter C-x )");
    let count = kept(&h);
    h.keys("C-u 9 C-x e");
    assert_eq!(kept(&h), count, "マクロでは書かない");
    let mut h = Harness::new("a|");
    for command in ["set-show-git-branch", "toggle-git-sidebar"] {
        h.keys("M-x").type_text(command).keys("Enter C-g");
    }

    // 次に起動したときも
    let kept = h.effects.iter().rev().find_map(|e| match e {
        Effect::Remember { key: "recentCommands", value, .. } => Some(value.clone()),
        _ => None,
    });
    assert_eq!(kept, Some(json!(["toggle-git-sidebar", "set-show-git-branch"])));
    let mut h = Harness::new("a|");
    h.editor
        .restore(json!({ "recentCommands": [3, "gone", "toggle-git-sidebar"] }).as_object().expect("object"));
    assert_eq!(items(&mut h)[..2], ["toggle-git-sidebar", "git-stop"]);
}

/// 使うたびに並びが変わっても、マクロは記録したものを選ぶ。
#[test]
fn a_macro_chooses_the_same_command_every_time() {
    let mut h = Harness::new("ab\ncd|");
    h.keys("C-x ( M-x").type_text("beginning-of-").keys("C-n C-n Enter C-x )");
    assert_eq!(h.state(), "ab\n|cd");
    h.keys("C-f C-x e");
    assert_eq!(h.state(), "ab\n|cd");
    h.keys("C-f C-x e");
    assert_eq!(h.state(), "ab\n|cd");
}

#[test]
fn a_network_path_is_not_listed_on_its_own() {
    let mut h = Harness::new("|");
    h.keys("C-x C-f C-a C-k");
    h.hold = true;
    h.type_text(r"\\server\share\x");
    assert!(h.held.iter().all(|e| !format!("{e:?}").contains("server")), "{:?}", h.held);
}

#[test]
fn commands_are_offered_with_what_they_do() {
    let mut h = Harness::new("|a");
    h.keys("M-x");
    h.type_text("save-buffer");
    let p = popup(&h);
    let at = p.items.iter().position(|item| item == "save-buffer").expect("save-buffer");
    assert_eq!(p.notes.len(), p.items.len());
    assert_eq!(p.notes[at], ["Save the current buffer", "C-x C-s"]);
}

/// 何かの途中でも、それを終わらせずに日本語入力を切り替えられる。
#[test]
fn the_input_method_is_switched_without_ending_what_is_going_on() {
    let toggles = |h: &Harness| h.effects.iter().filter(|e| matches!(e, Effect::ToggleInputMethod)).count();
    for key in ["C-\\", "C-¥"] {
        let mut h = Harness::new("ab|c");
        h.keys("C-x C-f").type_text("x").keys(key).type_text("y");
        assert!(input(&h).ends_with("xy"), "{:?}", h.editor.prompt());
        assert_eq!((toggles(&h), h.message()), (1, ""));
    }
    let mut h = Harness::new("|abc abd");
    h.keys("C-s").type_text("ab").keys("C-\\").type_text("d");
    assert_eq!(h.state(), "abc abd|", "検索の続き");
    assert_eq!(toggles(&h), 1);
    h.keys("Enter M-< M-%").type_text("a").keys("Enter").type_text("x").keys("Enter C-\\ y y");
    assert_eq!((h.text().as_str(), toggles(&h)), ("xbc xbd", 2));
}

/// コマンドの名前に日本語は無いので、入れたままでも、そのまま打てる。
#[test]
fn names_of_commands_are_typed_without_conversion() {
    for command in ["execute-extended-command", "where-is"] {
        let mut h = Harness::new("|");
        h.command(command);
        assert!(!h.editor.accepts_text(), "{command}");
        h.type_text("kill-l");
        assert_eq!(input(&h), "kill-l");
    }
    let mut h = Harness::new("|");
    assert!(h.keys("C-x C-f").editor.accepts_text());
}

#[test]
fn candidates_are_turned_by_the_page() {
    let mut h = Harness::new("|");
    let at = |h: &Harness| match h.frame().bottom {
        Bottom::Prompt { popup, .. } => popup.selected.map(|s| popup.items[s].clone()),
        Bottom::Echo(e) => panic!("not prompting: {e}"),
    };
    h.keys("M-x");
    let first = popup(&h).items;
    h.keys("C-v");
    let second = popup(&h).items;
    assert!(!first.iter().any(|i| second.contains(i)), "{second:?}");
    assert_eq!(at(&h).as_ref(), second.first());
    h.keys("M-v");
    assert_eq!((popup(&h).items, at(&h).as_ref()), (first.clone(), first.first()));
    h.keys("PageUp");
    assert_eq!(at(&h).as_ref(), first.first(), "端では止まる");
    h.keys("C-x C-f C-g").keys("M-x").type_text("zzz").keys("C-v");
    assert_eq!(at(&h), None);
}

fn pick(h: &mut Harness, pick: Pick) {
    let _ = h.send(Input::Candidate(pick));
}

fn count(h: &Harness) -> String {
    let Bottom::Prompt { count, .. } = h.frame().bottom else { panic!("prompt") };
    count
}

/// 候補は、指すだけで選ばれ、押せば確定する。元: elecxzy `components/Minibuffer.dom.test.ts`
#[test]
fn candidates_are_chosen_by_the_mouse() {
    let mut h = Harness::new("a\nb|");
    h.keys("M-x").type_text("beginning-of-");
    assert_eq!(count(&h), "-/2");
    pick(&mut h, Pick::Point(1));
    assert_eq!((popup(&h).selected, count(&h).as_str()), (Some(1), "2/2"));
    pick(&mut h, Pick::Accept(9));
    assert_eq!(popup(&h).selected, Some(1), "もう無い候補は、選ばない");
    pick(&mut h, Pick::Accept(0));
    assert_eq!(h.state(), "|a\nb");
    pick(&mut h, Pick::Accept(0));
    assert_eq!(h.state(), "|a\nb", "問いが無ければ、何もしない");
}

#[test]
fn the_wheel_turns_the_page() {
    let mut h = Harness::new("|");
    h.keys("M-x");
    let first = popup(&h).items;
    pick(&mut h, Pick::Turn(1));
    let second = popup(&h);
    assert!(second.items != first && second.selected == Some(0), "{second:?}");
    pick(&mut h, Pick::Turn(-1));
    assert_eq!(popup(&h).items, first);
}

/// 低いウィンドウでは、入る分だけを 1 画面にする。送っても飛ばさず、指しても並びが動かない。
#[test]
fn a_low_window_shows_the_candidates_that_fit() {
    let mut h = Harness::new("|");
    let _ = h.send(Input::Resize { width: 80., height: 6.5, line_height: 1., sizes: SIZES });
    h.keys("M-x");
    let mut seen = Vec::new();
    for page in 0..4 {
        let shown = popup(&h);
        assert_eq!((shown.items.len(), shown.first), (5, page * 5));
        for n in (0..5).rev() {
            pick(&mut h, Pick::Point(shown.first + n));
            assert_eq!(popup(&h), Popup { selected: Some(n), ..shown.clone() }, "指した所は、そのまま");
        }
        seen.extend(shown.items);
        pick(&mut h, Pick::Turn(1));
    }
    let _ = h.send(Input::Resize { width: 80., height: 25., line_height: 1., sizes: SIZES });
    pick(&mut h, Pick::Point(0));
    assert_eq!(popup(&h).items, seen[..12], "どれも飛ばしていない");
}

/// マクロには、番号では残せない。残せないことを、その場で言う。
#[test]
fn a_macro_does_not_take_the_mouse() {
    let mut h = Harness::new("a\nb|");
    h.keys("C-x ( M-x").type_text("beginning-of-");
    pick(&mut h, Pick::Accept(1));
    let Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("prompt") };
    assert_eq!(notice.as_deref(), Some("Choose with the keys while recording a macro"));
    h.keys("C-g C-x )");
    assert_eq!(h.state(), "a\nb|");
}

/// 入力欄の、画面の左端から `x` 文字の所を押した。
fn click_field(h: &mut Harness, x: f32) {
    let _ = h.send(Input::ClickField { x });
}

/// 入力欄を押すと、そこへカーソルが動く。左や右の外なら、端になる。
#[test]
fn a_click_moves_the_cursor_in_the_field() {
    for (x, expected) in
        [(0., "-日本ab"), (2.1, "日-本ab"), (4.1, "日本-ab"), (5.1, "日本a-b"), (60., "日本ab-")]
    {
        let mut h = Harness::default();
        h.keys("M-x").type_text("日本ab");
        let Bottom::Prompt { label, .. } = h.frame().bottom else { panic!("no prompt") };
        let left = h.frame().bottom_margin + label.chars().count() as f32;
        click_field(&mut h, if x == 0. { 0. } else { left + x });
        h.type_text("-");
        assert_eq!(input(&h), expected, "{x}");
    }
}

/// 長く打って左へ送ってあれば、見えている文字の所に置く。
#[test]
fn a_click_lands_on_the_letter_that_is_seen() {
    let mut h = Harness::default();
    let typed: String = (0..300).map(|n| char::from(b'a' + (n % 26) as u8)).collect();
    h.keys("M-x").type_text(&typed);
    let Bottom::Prompt { label, input: row, .. } = h.frame().bottom else { panic!("no prompt") };
    assert!(row.scroll_x > 0.);
    let left = h.frame().bottom_margin + label.len() as f32;
    // 押した文字が動いていけば、2 度目は別の所を押すことになる
    for _ in 0..2 {
        click_field(&mut h, left + 3.);
        let Bottom::Prompt { cursor, input: now, .. } = h.frame().bottom else { panic!("no prompt") };
        assert!((cursor as f32 - row.scroll_x - 3.).abs() <= 1., "{cursor} {}", row.scroll_x);
        assert_eq!(now.scroll_x, row.scroll_x, "並びは動かない");
    }
    // カーソルが外へ出れば付いていき、短くなれば戻る
    let seen = |h: &Harness| {
        let Bottom::Prompt { cursor, input, .. } = h.frame().bottom else { panic!("no prompt") };
        (input.scroll_x, cursor as f32 >= input.scroll_x)
    };
    assert_eq!(seen(h.keys("C-a")), (0., true));
    assert!(matches!(seen(h.keys("C-e")), (x, true) if x > 0.));
    h.keys("C-a").type_text("zz").keys("C-k");
    assert_eq!(seen(&h), (0., true));
}

/// 右の端の字や、欄の右の外を、続けて押しても、並びは動かない。
#[test]
fn the_right_end_of_the_field_can_be_pressed_again() {
    for keys in ["C-a", "C-b"] {
        for back in 0..6 {
            let mut h = Harness::default();
            h.keys("M-x").type_text(&"x".repeat(300)).keys(keys);
            let scroll = |h: &Harness| {
                let Bottom::Prompt { input, .. } = h.frame().bottom else { panic!("no prompt") };
                input.scroll_x
            };
            let (before, right) = (scroll(&h), h.frame().bottom_rect.width);
            for _ in 0..2 {
                click_field(&mut h, right - back as f32 * 0.5);
                assert_eq!(scroll(&h), before, "{keys} {back}");
            }
        }
    }
}

/// 選んであった所と、断られた理由と、打ちかけのキーは、押したら消える。
#[test]
fn a_click_in_the_field_starts_afresh() {
    let mut h = Harness::new("|test");
    h.keys("M-x").type_text("zzz").keys("Enter C-a C-Space C-e C-x");
    click_field(&mut h, 60.);
    assert!(matches!(h.frame().bottom, Bottom::Prompt { notice: None, .. }));
    h.type_text("h");
    assert_eq!((input(&h).as_str(), h.text().as_str()), ("zzzh", "test"));
    // 問いが無ければ、何も起きない
    h.keys("C-g");
    click_field(&mut h, 3.);
    h.type_text("h");
    assert_eq!(h.state(), "h|test");
}

/// 答えるまでできないことは、黙って捨てずに、そう伝える。
#[test]
fn what_waits_for_the_answer_says_so() {
    let mut h = Harness::new("one|\ntwo");
    h.write("a.txt", "a");
    let window = h.window();
    for refused in [
        Input::Click { window, x: 1., y: 1.5, extend: false, clicks: 1 },
        Input::Press { window: Some(window), action: Action::Command("undo") },
        Input::Drop { window: None, paths: vec![root().join("a.txt")] },
    ] {
        h.keys("M-x").type_text("zz");
        let _ = h.send(refused.clone());
        let Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("the question is gone") };
        assert_eq!(notice.as_deref(), Some("C-g to cancel, or answer this first"), "{refused:?}");
        h.type_text("z");
        assert!(matches!(h.frame().bottom, Bottom::Prompt { notice: None, .. }), "打てば消える");
        assert_eq!(input(&h), "zzz");
        h.keys("C-g");
        assert_eq!(h.state(), "one|\ntwo");
    }
}

/// 欄の左端も中身も、打ち直すときには違うことがある。押した所は、マクロに残せない。
#[test]
fn a_click_in_the_field_is_refused_in_a_macro() {
    let mut h = Harness::new("|test");
    h.keys("C-x ( M-x").type_text("zz");
    click_field(&mut h, 0.);
    let Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("no prompt") };
    assert_eq!(notice.as_deref(), Some("Move with the keys while recording a macro"));
    h.type_text("a");
    assert_eq!(input(&h), "zza");
}
