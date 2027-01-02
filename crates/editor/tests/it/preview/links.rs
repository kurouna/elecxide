//! リンクと、コードを写すこと。

use editor::{Action, Effect, Input};
use settings::Settings;
use testkit::{Harness, root};

use super::{preview, window};

fn follow(source: &str) -> Harness {
    let mut h = Harness::default();
    h.write("docs/日本語.md", "found");
    h.write("other.md", "found");
    h.open("docs/a.md", source);
    h.keys("C-c v Enter");
    h
}

fn browsed(h: &Harness) -> Option<&str> {
    h.effects.iter().find_map(|e| if let Effect::Browse(to) = e { Some(to.as_str()) } else { None })
}

#[test]
fn addresses_go_to_the_browser() {
    for to in ["https://example.com/a?b#c", "HTTP://example.com", "mailto:a@example.com", "tel:123"] {
        assert_eq!(browsed(&follow(&format!("[x](<{to}>)"))), Some(to));
    }
}

/// 押しただけでプログラムが動いたり、ほかの PC に名乗ったりしない。
#[test]
fn dangerous_links_are_not_opened() {
    let links = [
        "javascript:alert(1)",
        "file://host/share/a.md",
        "//host/share/a.md",
        "ms-settings:x",
        r"\\\\host\\a.md",
        "%2F%2Fhost/a.md",
    ];
    for to in links {
        let h = follow(&format!("[x](<{to}>)"));
        assert!(h.message().starts_with("Not opened: "), "{to}: {}", h.message());
        assert!(browsed(&h).is_none() && h.shares.is_empty(), "{to}");
        assert_eq!(h.editor.buffer().name, "*Markdown Preview: a.md*");
    }
}

#[test]
fn files_are_opened_from_the_folder_of_the_source() {
    for to in [
        "%E6%97%A5%E6%9C%AC%E8%AA%9E.md",
        "./日本語.md",
        "../other.md",
        "../other.md#part",
        "sub/../日本語.md",
    ] {
        let h = follow(&format!("[x](<{to}>)"));
        assert_eq!(h.text(), "found", "{to}: {}", h.message());
    }
    let whole = root().join("other.md").to_string_lossy().replace('\\', "/");
    assert_eq!(follow(&format!("[x](<file:///{}>)", whole.trim_start_matches('/'))).text(), "found");
}

/// `C:a` は、そのドライブで今いるフォルダを指す。どこかはプログラムの起こし方で変わるので、文書の所から探す。
#[test]
#[cfg(windows)]
fn a_drive_without_a_root_is_read_from_the_document() {
    assert_eq!(follow("[x](<C:../other.md>)").text(), "found");
    assert_eq!(follow("[x](<c:日本語.md>)").text(), "found");
    let h = follow("[x](<Z:other.md>)");
    assert_eq!(h.message(), "(New file)");
    assert_eq!(h.editor.buffer().path.as_deref(), Some(std::path::Path::new(r"Z:\other.md")));
}

#[test]
fn names_are_found_in_the_same_document() {
    let long = "text\n\n".repeat(50);
    let source = |to: &str| format!("[x](<{to}>)\n\n{long}## 日本 語\n\nafter\n\n{long}");
    for to in ["#日本-語", "#%E6%97%A5%E6%9C%AC-%E8%AA%9E"] {
        let h = follow(&source(to));
        assert!(h.state().contains("|日本 語"), "{}", h.message());
        assert_eq!(window(&h).rows[0].text, "日本 語", "いちばん上に出す");
    }
    let mut h = follow(&source("#none"));
    assert_eq!(h.message(), "No such anchor: #none");
    h = follow(&source("#日本-語"));
    h.keys("C-u C-Space");
    assert!(h.state().starts_with("|x"), "元の所へ戻れる");
}

#[test]
fn links_are_walked_with_tab() {
    let mut h = preview(60, 20, "[a](x) b [c](y)\n\n[d](z)\n");
    h.keys("Tab");
    assert_eq!(h.state(), "a b |c\n\nd");
    h.keys("Tab Tab");
    assert_eq!((h.state().as_str(), h.message()), ("a b c\n\n|d", "No more links"));
    h.keys("S-Tab S-Tab");
    assert_eq!(h.state(), "|a b c\n\nd");
    h.keys("C-f Enter");
    assert_eq!(h.message(), "No link at the cursor");
}

/// 描く側は、リンクの文字の上でだけ押せるようにする。
#[test]
fn a_link_can_be_pressed_where_it_is_drawn() {
    let mut h = preview(60, 20, "see [the *site*](https://a.example) now\n");
    let row = window(&h).rows.remove(0);
    let [(at, action)] = &row.spots[..] else { panic!("{:?}", row.spots) };
    assert_eq!((&row.text[at.clone()], action), ("the site", &Action::Follow(4)));
    let press = Input::Press { window: Some(h.window()), action: action.clone() };
    let _ = h.send(press);
    assert_eq!(browsed(&h), Some("https://a.example"));
}

const CODE: &str = "text\n\n```rust\nlet a = 1;\n\n  b\n\n\n```\n\n    \n\n```\n\n```\n";

fn copy(h: &mut Harness, code: usize) {
    let press = Input::Press { window: Some(h.window()), action: Action::CopyCode(code) };
    let _ = h.send(press);
}

#[test]
fn code_is_copied_as_it_is_shown() {
    let mut h = preview(60, 20, CODE);
    h.editor.configure(Settings { clipboard_integration: false, ..Settings::default() });
    copy(&mut h, 0);
    assert_eq!(h.host.clipboard.as_deref(), Some("let a = 1;\n\n  b"), "連動させない設定でも、押せば入る");
    assert_eq!(h.message(), "Copied");
    assert!(window(&h).codes[0].is_copied);
    h.elapse();
    assert!(!window(&h).codes[0].is_copied);
    h.keys("C-x b * s c Enter C-y");
    assert_eq!(h.text(), "let a = 1;\n\n  b");
}

/// 中身の無いコードを写しても、何も起きない。
#[test]
fn empty_code_is_not_copied() {
    for source in ["```\n```\n", "```\n", "a\n\n```rust\n```"] {
        let mut h = preview(60, 20, source);
        for code in 0..2 {
            copy(&mut h, code);
        }
        assert_eq!(h.host.clipboard, None, "{source:?}");
    }
}

/// 続けて押すと、最後に押してから数え直す。
#[test]
fn copying_again_keeps_the_mark() {
    let mut h = preview(60, 20, CODE);
    copy(&mut h, 0);
    copy(&mut h, 0);
    let timers = h.effects.iter().filter(|e| matches!(e, Effect::Timer { .. })).count();
    assert_eq!(timers, 1);
    // プレビューを閉じたら、印を消す時計も要らない
    h.keys("C-x k Enter");
    assert!(!h.effects.iter().any(|e| matches!(e, Effect::Timer { .. })));
}

#[test]
fn empty_code_does_not_clear_the_clipboard() {
    let mut h = preview(60, 20, CODE);
    h.host.clipboard = Some("kept".into());
    copy(&mut h, 1);
    copy(&mut h, 9);
    assert_eq!((h.host.clipboard.as_deref(), h.message()), (Some("kept"), ""));
}

#[test]
fn copying_does_not_change_the_pane() {
    let mut h = preview(60, 20, CODE);
    h.keys("C-x 3");
    let other = h.frame().windows.iter().find(|w| w.id != h.window()).expect("two").id;
    let focus = h.window();
    let _ = h.send(Input::Press { window: Some(other), action: Action::CopyCode(0) });
    assert_eq!((h.window(), h.message()), (focus, "Copied"));
}

#[test]
fn the_code_at_the_cursor_is_copied_by_a_key() {
    let mut h = preview(60, 20, CODE);
    h.keys("w");
    assert_eq!(h.message(), "No code block at the cursor");
    h.keys("n n w");
    assert_eq!(h.host.clipboard.as_deref(), Some("let a = 1;\n\n  b"));
}

/// 書き方の足りない行き先は、補ってから渡す。
#[test]
fn a_typed_address_goes_to_the_browser() {
    let cases = [
        ("example.com/a", "https://example.com/a"),
        ("example.com:8080", "https://example.com:8080"),
        (" https://example.com/a?b#c ", "https://example.com/a?b#c"),
        ("http://example.com", "http://example.com"),
        ("HTTPS://example.com", "HTTPS://example.com"),
        ("localhost:3000/x", "http://localhost:3000/x"),
        ("LocalHost", "http://LocalHost"),
        ("127.0.0.1:80", "http://127.0.0.1:80"),
        ("[::1]:3000", "http://[::1]:3000"),
        ("例え.jp", "https://例え.jp"),
        ("example.com/login?next=https://a.com", "https://example.com/login?next=https://a.com"),
        ("web.archive.org/web/2020/https://a.com", "https://web.archive.org/web/2020/https://a.com"),
    ];
    for (typed, expected) in cases {
        let mut h = Harness::new("|");
        h.command("navigate-url").type_text(typed).keys("Enter");
        assert_eq!(browsed(&h), Some(expected), "{typed}: {}", h.message());
    }
}

#[test]
fn an_address_that_is_not_of_the_web_is_refused() {
    let refused = [
        "",
        "  ",
        "javascript:alert(1)",
        "javascript:1",
        "file:///C:/a.html",
        "mailto:a@example.com",
        "ms-settings:x",
        "C:\\a.exe",
        r"\\host\share",
        "//host/share",
        "https://",
        "https:example.com",
        "https:///a",
        "a b",
        "https://a b",
        "?q",
        "/a",
        "#a",
    ];
    for typed in refused {
        let mut h = Harness::new("|");
        h.execute("navigate-url", &[typed]);
        assert_eq!(browsed(&h), None, "{typed}");
        assert!(h.message().starts_with("Not a web address"), "{typed}: {}", h.message());
    }
}
