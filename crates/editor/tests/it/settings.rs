//! 元: elecxzy `keybinds/ConfigCommands.test.ts`、`utils/minibufferUtils.test.ts`

use constants::editing::DATETIME_FORMATS;
use editor::{Bottom, Effect, HostEvent, Input, Store};
use serde_json::{Value, json};
use settings::{Setting, Settings};
use style::Face;
use testkit::{Harness, SIZES, WIDE_FONT};

fn remembered(h: &Harness) -> Vec<(&'static str, Value)> {
    let kept = |e: &Effect| match e {
        Effect::Remember { store: Store::Settings, key, value } => Some((*key, value.clone())),
        _ => None,
    };
    h.effects.iter().filter_map(kept).collect()
}

#[test]
fn turning_a_flag_on_and_off() {
    let mut h = Harness::new("|");
    h.command("set-electric-pair-mode");
    assert_eq!(h.editor.prompt().expect("prompt").0, "Electric pair mode (on/off) (default off): ");
    h.type_text("maybe").keys("Enter");
    assert!(h.editor.prompt().is_some(), "誤りなら閉じない");
    h.keys("C-a C-k").type_text("yes").keys("Enter");
    assert_eq!((h.message(), h.editor.settings().electric_pair), ("Electric pair mode: on", true));
    h.command("get-electric-pair-mode");
    assert_eq!(h.message(), "Electric pair mode: on");
    h.command("electric-pair-mode");
    assert_eq!((h.message(), h.editor.settings().electric_pair), ("electric-pair-mode disabled", false));
    assert_eq!(remembered(&h), [("electricPairMode", json!(true)), ("electricPairMode", json!(false))]);
}

#[test]
fn a_number_stays_in_its_range() {
    let mut h = Harness::new("|");
    h.command("set-tab-width");
    assert_eq!(h.editor.prompt().expect("prompt").0, "Tab width (default 4): ");
    for wrong in ["0", "17", "x", "-3"] {
        h.type_text(wrong).keys("Enter");
        assert!(h.editor.prompt().is_some(), "{wrong}");
        h.keys("C-a C-k");
    }
    h.type_text("8").keys("Enter");
    assert_eq!((h.message(), h.editor.settings().tab_width), ("Tab width set to 8", 8));
    h.command("set-tab-width").keys("Enter");
    assert_eq!(h.editor.settings().tab_width, 8, "何も打たなければ今のまま");
}

#[test]
fn a_smaller_limit_applies_at_once() {
    let mut h = Harness::new("|a\nb\nc\n");
    h.keys("M-w").command("kill-whole-line").keys("C-n").command("kill-whole-line");
    h.command("set-kill-ring-max").type_text("1").keys("Enter");
    assert_eq!(h.editor.kill_ring().iter().count(), 1);
}

#[test]
fn every_setting_has_its_commands_and_reads_back() {
    let h = Harness::new("|");
    let options = Settings::default();
    let sets =
        h.editor.commands().iter().filter(|c| c.name.starts_with("set-") && c.name != "set-mark-command");
    assert!(sets.count() >= Setting::all().count());
    for key in ["tabWidth", "lineWrapping", "displayDateTimeFormat", "killRingDeindentMode"] {
        let setting = Setting::find(key).expect(key);
        let value = setting.get(&options);
        let mut changed = options.clone();
        assert_eq!(setting.set(&mut changed, &value), Some(()));
        assert_eq!(changed, options);
        assert_eq!(setting.set(&mut changed, &json!([])), None);
    }
}

#[test]
fn colours_can_be_turned_off() {
    let mut h = Harness::new("|a");
    h.command("font-lock-mode");
    assert!(!h.editor.settings().font_lock);
}

/// 表にある切り替えのコマンドすべて。増えた項目も、ここで試される。
#[test]
fn every_toggle_changes_only_its_setting_and_goes_back() {
    let mut count = 0;
    for (s, &command) in Setting::all().flat_map(|s| s.toggles.iter().map(move |t| (s, t))) {
        let mut h = Harness::new("|");
        let first = h.editor.settings().clone();
        let was = s.get(&first) == json!(true);
        for on in [!was, was] {
            h.effects.clear();
            h.command(command);
            let word = if on { "enabled" } else { "disabled" };
            assert_eq!(h.message(), format!("{command} {word}"));
            let mut expected = first.clone();
            s.set(&mut expected, &json!(on)).expect(command);
            assert_eq!(h.editor.settings(), &expected, "{command}");
            assert_eq!(remembered(&h), [(s.key, json!(on))], "{command}");
        }
        count += 1;
    }
    assert!(count >= 20, "{count}");
}

/// コマンドで切り替えた前と後で、同じ操作の結果を比べる。
fn around(command: &str, marked: &str, act: impl Fn(&mut Harness) -> String) -> [String; 2] {
    [false, true].map(|toggled| {
        let mut h = Harness::with_settings(Settings { wrap_column: 7, ..Settings::default() });
        h.open("a.rs", marked);
        if toggled {
            h.command(command);
        }
        act(&mut h)
    })
}

/// 設定が変わるだけでなく、開いているバッファの挙動がその場で変わる。
#[test]
fn toggles_take_effect_at_once_while_typing() {
    let typed = |text: &'static str| move |h: &mut Harness| h.type_text(text).state();
    let keys = |keys: &'static str| move |h: &mut Harness| h.keys(keys).state();
    let copied = |h: &mut Harness| {
        h.keys("M-w");
        h.host.clipboard.clone().unwrap_or_default()
    };
    assert_eq!(around("auto-fill-mode", "aaa bbb|", typed(" c")), ["aaa bbb c|", "aaa bbb\nc|"]);
    assert_eq!(around("electric-pair-mode", "|", typed("(")), ["(|", "(|)"]);
    assert_eq!(around("electric-indent-mode", "    a|", keys("Enter")), ["    a\n|", "    a\n    |"]);
    assert_eq!(around("kill-region-dwim", "one two|", keys("C-w")), ["one two|", "one |"]);
    assert_eq!(around("kill-ring-deindent-mode", "x\n  |a\n    b\n¦", copied), ["a\n    b\n", "a\n  b\n"]);
}

#[test]
fn toggles_take_effect_at_once_on_the_screen() {
    let faces = |face: Face| {
        move |h: &mut Harness| {
            let rows = h.frame().windows.remove(0).rows;
            let has = |r: &editor::Row| r.tint == Some(face) || r.spans.iter().any(|(_, f)| *f == face);
            rows.iter().filter(|r| has(r)).count().to_string()
        }
    };
    for command in ["hl-line-mode", "global-hl-line-mode"] {
        assert_eq!(around(command, "a\n|b\nc", faces(Face::CurrentLine)), ["0", "1"], "{command}");
    }
    assert_eq!(around("show-paren-mode", "|(a)", faces(Face::Paren)), ["1", "0"]);
    let suggested = |h: &mut Harness| faces(Face::Suggestion)(h.type_text("s"));
    assert_eq!(around("completion-preview-mode", "resultAccumulator re|", suggested), ["0", "1"]);
    let rows = |h: &mut Harness| h.frame().windows[0].rows.len().to_string();
    assert_eq!(around("toggle-line-wrapping", &format!("|{}", "a".repeat(100)), rows), ["1", "2"]);
    let number = |h: &mut Harness| h.frame().windows[0].rows[0].number.is_some().to_string();
    assert_eq!(around("line-number-mode", "|a", number), ["false", "true"]);
    let tabs = |h: &mut Harness| h.frame().tabs.is_some().to_string();
    assert_eq!(around("toggle-file-tabs", "|a", tabs), ["false", "true"]);
}

#[test]
fn toggles_decide_what_is_remembered() {
    let place = |h: &mut Harness| {
        h.effects.clear();
        h.keys("C-x k Enter");
        let is_place = |e: &Effect| matches!(e, Effect::Remember { key: "savedPlaces", .. });
        h.effects.iter().any(is_place).to_string()
    };
    assert_eq!(around("save-place-mode", "one|", place), ["true", "false"]);
    let session = |h: &mut Harness| {
        h.editor.restore_session(&serde_json::Map::new());
        h.effects.clear();
        let _ = h.send(Input::Host(editor::HostEvent::Activated(false)));
        let is_session = |e: &Effect| matches!(e, Effect::Remember { key: "session", .. });
        h.effects.iter().any(is_session).to_string()
    };
    assert_eq!(around("desktop-save-mode", "one|", session), ["true", "false"]);
}

/// 選んだ配色と、書き残された配色。
fn theme(h: &Harness) -> (&str, Vec<Value>) {
    (&h.editor.settings().theme, remembered(h).into_iter().map(|(_, value)| value).collect())
}

#[test]
fn a_theme_is_shown_while_choosing() {
    let mut h = Harness::new("|");
    h.command("set-theme");
    assert_eq!(theme(&h), ("classic", vec![]), "今の配色を選んだ所から始まる");
    h.keys("Down");
    assert_eq!(theme(&h), ("slate-dark", vec![]));
    h.type_text("nor");
    assert_eq!(theme(&h), ("nord", vec![]));
    h.keys("Enter");
    assert_eq!((h.message(), theme(&h)), ("Theme set to nord", ("nord", vec![json!("nord")])));

    h.command("set-theme").type_text("gruv");
    assert_eq!(h.editor.settings().theme, "gruvbox");
    h.keys("C-g");
    assert_eq!(theme(&h).0, "nord", "やめれば元に戻る");
}

#[test]
fn a_change_made_while_choosing_is_not_lost() {
    let mut h = Harness::new("|");
    h.command("set-theme").type_text("nord");
    let mut changed = Settings { tab_width: 8, ..Settings::default() };
    changed.theme = "forest".into();
    h.editor.configure(changed.clone());
    assert_eq!(h.editor.settings().theme, "nord");
    h.keys("C-g");
    assert_eq!(h.editor.settings(), &changed);
}

#[test]
fn every_effect_has_its_command_and_key() {
    let mut h = Harness::new("|");
    let names = [
        "Light Particle",
        "Cyber Trace",
        "Prismatic Nova",
        "Arcane Sigil",
        "Inferno Flame",
        "Phantom Merge",
        "Rubber Slime",
        "Quantum Tunnel",
        "Kawaii Shower",
    ];
    for (key, name) in (1..).zip(names).chain([(0, "off")]) {
        h.keys(&format!("C-c {key}"));
        assert_eq!(
            (h.message(), &*h.editor.settings().cursor_vfx),
            (&*format!("Cursor VFX set to {name}"), name)
        );
    }
    h.command("set-cursor-vfx").type_text("cyber").keys("Enter");
    assert_eq!(h.editor.settings().cursor_vfx, "Cyber Trace");
}

/// 元: elecxzy の `C-u N M-x set-cursor-vfx`。4 匹目は elecxide だけ。
#[test]
fn a_number_before_the_command_picks_the_cat() {
    let mut h = Harness::new("|");
    let now = |h: &Harness| (h.editor.settings().cursor_vfx.clone(), h.editor.settings().elenyan_variant);
    for (keys, cat) in [("C-u 2", 2), ("C-u 4", 4), ("C-u 3", 3), ("C-u 9", 1), ("C-u", 4), ("C-u 0", 1)] {
        h.keys(keys).keys("M-x").type_text("set-cursor-vfx").keys("Enter");
        h.type_text("elenyan");
        assert_eq!(now(&h), ("Elenyan".into(), cat), "{keys}: 選ぶ前から見える");
        h.keys("Enter");
        assert_eq!(now(&h), ("Elenyan".into(), cat), "{keys}");
    }
    h.keys("C-u 2 M-x").type_text("set-cursor-vfx-elenyan").keys("Enter");
    assert_eq!(now(&h), ("Elenyan".into(), 2));
    // 数を付けなければ、前に選んだ猫のまま。ほかの演出は、猫を変えない
    h.command("set-cursor-vfx-elenyan");
    assert_eq!(now(&h), ("Elenyan".into(), 2));
    h.keys("C-u 3 M-x").type_text("set-cursor-vfx-cyber-trace").keys("Enter");
    assert_eq!(now(&h), ("Cyber Trace".into(), 2));
    // やめれば、猫も元に戻る
    h.keys("C-u 4 M-x").type_text("set-cursor-vfx").keys("Enter").type_text("elenyan").keys("C-g");
    assert_eq!(now(&h), ("Cyber Trace".into(), 2));
}

#[test]
fn the_smooth_cursor_is_asked_for_and_told() {
    let mut h = Harness::new("|");
    h.command("get-smooth-cursor");
    assert_eq!(h.message(), "Smooth cursor: off");
    h.command("set-smooth-cursor").type_text("on").keys("Enter");
    assert_eq!((h.message(), h.editor.settings().smooth_cursor), ("Smooth cursor: on", true));
    h.command("get-smooth-cursor");
    assert_eq!(h.message(), "Smooth cursor: on");
}

#[test]
fn the_crt_is_turned_to_the_other_look() {
    let mut h = Harness::new("|");
    let shown = |h: &Harness| h.editor.settings().shows_crt(&h.editor.settings().theme());
    h.command("terminal-green-theme");
    assert!(shown(&h));
    h.command("crt-effect-mode");
    assert_eq!((h.message(), shown(&h)), ("CRT screen effect set to off", false));
    h.command("crt-effect-mode");
    assert!(shown(&h));
    h.command("set-crt-effect-mode").type_text("auto").keys("Enter");
    h.command("nord-theme");
    assert!(!shown(&h));
}

#[test]
fn every_theme_has_its_command() {
    let mut h = Harness::new("|");
    for name in style::Theme::names() {
        h.command(&format!("{name}-theme"));
        assert_eq!((h.message().to_owned(), theme(&h).0), (format!("Theme set to {name}"), name));
    }
    h.command("default-theme");
    assert_eq!(theme(&h).0, "classic");
}

fn prompt(h: &Harness) -> String {
    match h.frame().bottom {
        Bottom::Prompt { label, .. } => label,
        echo => panic!("{echo:?}"),
    }
}

/// 設定のファイルを、置き場所を知らなくても開ける。
#[test]
fn the_files_of_the_settings_can_be_opened() {
    for (command, name) in [
        ("show-config", "config.json"),
        ("show-color-config", "color-config.json"),
        ("show-keybinds-config", "keybinds.json"),
    ] {
        let mut h = Harness::new("|");
        h.write(&format!("config/{name}"), "{ \"a\": 1 }");
        h.command(command);
        assert_eq!((h.editor.buffer().name.as_str(), h.text().as_str()), (name, "{ \"a\": 1 }"), "{command}");
        assert!(!h.editor.buffer().read_only);
        let mut h = Harness::new("|");
        h.command(command);
        assert_eq!((h.editor.buffer().name.as_str(), h.message()), (name, "(New file)"), "まだ無い {name}");
    }
}

#[test]
fn installed_fonts_are_offered() {
    let mut h = Harness::new("|");
    h.command("set-default-font").type_text("beta").keys("Down");
    assert_eq!(h.editor.settings().fonts, ["Beta Mono"], "選ぶだけで見える");
    h.keys("Enter");
    assert_eq!(
        (h.message(), &h.editor.settings().fonts[..]),
        ("Default font set to \"Beta Mono\"", &["Beta Mono".to_owned()][..])
    );
    h.command("set-default-font").type_text("Mine, Alpha Mono").keys("Enter");
    assert_eq!(h.editor.settings().fonts, ["Mine", "Alpha Mono"]);
}

/// 何も打たずに Enter なら、標準の書体に戻る。何に戻ったかも分かる。
#[test]
fn an_empty_answer_goes_back_to_the_standard_fonts() {
    let standard = Settings::default().fonts;
    for typed in ["", "default"] {
        let mut h = Harness::new("|");
        h.editor.configure(Settings { fonts: vec!["Mine".into(), "Other".into()], ..Settings::default() });
        h.command("set-default-font");
        assert_eq!(prompt(&h), "Default font (now Mine, …; empty for \"JetBrains Mono\", …): ");
        assert_eq!(h.editor.settings().fonts[0], "Mine", "尋ねているだけでは変えない");
        h.type_text(typed).keys("Enter");
        assert_eq!(h.editor.settings().fonts, standard, "{typed}");
        assert!(h.message().starts_with("Default font reset to \"JetBrains Mono\", "), "{}", h.message());
        let kept = |e: &Effect| matches!(e, Effect::Remember { key: "fontFamily", .. });
        assert!(h.effects.iter().any(kept), "ファイルにも書く");
    }
}

/// elecxzy と同じく、`書体-大きさ` とも打てる。
#[test]
fn a_font_can_be_typed_with_its_size() {
    let mut h = Harness::new("|");
    h.command("set-default-font").type_text("Alpha Mono-18").keys("Enter");
    let s = h.editor.settings();
    assert_eq!((&s.fonts[..], s.font_size), (&["Alpha Mono".to_owned()][..], 18));
    assert_eq!(h.message(), "Default font set to \"Alpha Mono\" at size 18");
    h.command("set-default-font").type_text("Alpha Mono-99").keys("Enter");
    assert!(prompt(&h).starts_with("Default font "), "直せるように、閉じない");
    h.keys("C-g");
    assert_eq!(h.editor.settings().font_size, 18);
    // 数で終わる名前もある
    let _ = h.send(Input::Host(HostEvent::Fonts(vec!["Old-9".into()])));
    for (typed, fonts) in [("Old-9", "Old-9"), ("A-b", "A-b"), ("-", "-")] {
        h.command("set-default-font").type_text(typed).keys("Enter");
        let s = h.editor.settings();
        assert_eq!((s.fonts.join(","), s.font_size), (fonts.into(), 18));
    }
}

#[test]
fn a_buffer_can_have_its_own_font() {
    let mut h = Harness::new(&format!("|{}\nnext", "a".repeat(100)));
    h.editor.configure(Settings { line_wrapping: true, ..Settings::default() });
    let _ = h.send(Input::Resize { width: 84., height: 26., line_height: 1., sizes: SIZES });
    h.keys("C-x 2");
    h.command("get-font");
    assert_eq!(
        h.message(),
        format!("Buffer font: {} (Default)", settings::show_fonts(&Settings::default().fonts))
    );
    h.command("set-font").type_text("beta").keys("Down Enter");
    assert_eq!(h.message(), "Buffer font set to \"Beta Mono\"");
    let shape = |h: &Harness| {
        let windows = h.frame().windows;
        windows.iter().map(|w| (w.fonts.join(","), w.gutter, w.rows[0].text.len())).collect::<Vec<_>>()
    };
    let wide = (WIDE_FONT.to_owned(), 1., 38);
    assert_eq!(shape(&h), [wide.clone(), wide.clone()], "倍の幅の文字は半分で折り返す");
    let window = h.window();
    let _ = h.send(Input::Click { window, x: 8.5, y: 0.5, extend: false, clicks: 1 });
    assert_eq!(h.editor.view().cursor(), 3);

    h.open("other.txt", &format!("|{}", "b".repeat(100)));
    assert_eq!(shape(&h).iter().filter(|w| **w == wide).count(), 1, "ほかのバッファは元のまま");
    h.command("set-font").type_text("beta").keys("Down Enter");
    let settings = h.editor.settings().clone();
    h.editor.configure(Settings { fonts: vec!["Mine".into()], ..settings });
    h.command("set-font");
    assert_eq!(prompt(&h), "Buffer font (now \"Beta Mono\"; empty for Mine): ");
    h.keys("Enter");
    assert_eq!(h.message(), "Buffer font reset to Mine");
    assert!(h.editor.buffer().fonts.is_empty());
    assert!(shape(&h).iter().all(|w| w.0.is_empty() || *w == wide), "{:?}", shape(&h));
}

/// `MM` は月で、`mm` は分。`HH:MM` と打っても時刻らしく見えるので、打つ前に分かるようにする。
#[test]
fn the_format_of_the_clock_is_suggested() {
    let mut h = Harness::new("|");
    let shown = |h: &Harness| match h.frame().bottom {
        Bottom::Prompt { popup, .. } => popup.items,
        Bottom::Echo(e) => panic!("not prompting: {e}"),
    };
    h.command("set-display-datetime-format");
    assert_eq!(shown(&h), DATETIME_FORMATS);
    h.type_text("HH:MM");
    assert_eq!(shown(&h)[0], "HH:mm", "大文字と小文字の違いが見える");
    h.keys("C-a C-k").type_text("HH").keys("Enter");
    assert_eq!(h.editor.settings().datetime_format, "HH", "打ったものを、候補に替えない");
    let doc = Setting::find("displayDateTimeFormat").expect("setting").doc;
    assert!(doc.contains("MM is the month") && doc.contains("mm the minute"), "{doc}");
}
