//! 元: elecxzy `electron/main/ConfigService.test.ts`、`config/ConfigSchema.test.ts`

use std::collections::BTreeSet;

use proptest::prelude::*;
use serde_json::{Value, json};
use settings::{Crt, CursorShape, InputMethod, Setting, Settings};
use style::{Color, Part, Theme};

#[test]
fn known_items_are_read() {
    let mut s = Settings::default();
    let problems = s.read(
        r#"{"tabWidth": 2, "lineNumberMode": true, "fontSize": 16, "japaneseInputMethod": "mozc", "theme": "nord",
            "fontFamily": "\"JetBrains Mono\", 'Meiryo', Consolas", "mozcHelperPath": "", "futureOption": [1]}"#,
    );
    assert_eq!(problems, [""; 0]);
    assert_eq!((s.tab_width, s.line_numbers, s.font_size, s.theme.as_str()), (2, true, 16, "nord"));
    assert_eq!(s.fonts, ["JetBrains Mono", "Meiryo", "Consolas"]);
    assert_eq!((s.input_method, &s.mozc_helper), (InputMethod::Mozc, &None));
}

/// elecxzy の `DEFAULT_CONFIG` と同じ。違えてあるもの (`docs/DIFFERENCES.md`) と、elecxzy に無いものは並べない。
#[test]
fn defaults_are_those_of_elecxzy() {
    let same = r#"{
        "fontSize": 14, "clipboardIntegration": true, "autoSave": true, "autoSaveInterval": 5,
        "autoRevertClean": true, "caseSensitiveSearch": false, "migemoSearch": true, "savePlaceMode": true,
        "maxUndoLimit": 100, "tabWidth": 4, "wrapColumn": 70, "autoFillMode": false, "lineNumberMode": false,
        "lineWrapping": false, "fontLockMode": true, "showParenMode": true, "hlLineMode": false,
        "electricPairMode": false, "electricIndentMode": false, "killRingMax": 60, "killRegionDwim": false,
        "killRingDeindentMode": false, "completionPreviewMode": false, "cursorVfx": "off", "elenyanVariant": 1, "smoothCursor": false,
        "displayDateTimeMode": false, "displayDateTimeFormat": "YYYY/MM/DD HH:mm", "showFileTabs": false,
        "showGitBranch": true, "enablePlugins": false, "pluginTimeout": 5, "shellCommandTimeout": 60,
        "claudeCliCommand": "claude -p", "antigravityCliCommand": "agy",
        "codexCliCommand": "codex exec --skip-git-repo-check -", "aiCliTimeout": 300, "aiCliConfirmChars": 20000,
        "japaneseInputMethod": "os", "japaneseInputContext": true, "mozcHelperPath": "", "mozcProfileDir": "",
        "theme": "classic", "pdfExportPageSize": "A4", "pdfExportLandscape": false, "pdfExportMarginMm": 15,
        "pdfExportHeaderFooter": false
    }"#;
    let same: Value = serde_json::from_str(same).expect("json");
    for (key, value) in same.as_object().expect("object") {
        let standard = Setting::find(key).expect(key).standard();
        assert_eq!(&standard, value, "{key}");
    }
}

#[test]
fn bad_values_keep_the_default_and_are_reported() {
    let mut s = Settings::default();
    let json = r#"{"tabWidth": 0, "fontSize": "big", "japaneseInputMethod": "x", "theme": "nope", "autoFillMode": 1}"#;
    let problems = s.read(json);
    assert_eq!(s, Settings::default());
    assert_eq!(problems.len(), 5);
    assert_eq!(problems[0], "invalid value for \"tabWidth\": 0");
    assert_eq!(s.read("[]"), ["top-level must be an object"]);
    assert!(s.read("{")[0].starts_with("invalid JSON"));
    assert_eq!(s, Settings::default());
}

#[test]
fn colours_are_kept_for_each_theme() {
    let mut s = Settings::default();
    let json = r##"{"nord": {"ui": {"cursor": "#ff0000"}}, "classic": {"ui": {"cursor": "#00ff00"}}}"##;
    assert_eq!(s.read_colors(json), [""; 0]);
    assert_eq!(s.theme().color(Part::Cursor), Color(0x00FF_00FF));
    s.theme = "nord".into();
    assert_eq!(s.theme().color(Part::Cursor), Color(0xFF00_00FF));
    s.theme = "dark".into();
    assert_eq!(s.theme(), style::Theme::named("dark"));

    let wrong = s.read_colors(r#"{"nord": {"ui": {"cursor": "red"}}, "nrod": {}}"#);
    assert_eq!(wrong, ["nord: invalid color: ui.cursor", "nrod: unknown theme"]);
}

/// 元: elecxzy `utils/crtEffect.test.ts`
#[test]
fn the_crt_follows_the_theme_unless_told_otherwise() {
    let (plain, terminal) = (Theme::named("nord"), Theme::named("terminal-amber"));
    let shown = |json: &str| {
        let mut s = Settings::default();
        assert_eq!(s.read(json), [""; 0]);
        (s.shows_crt(&plain), s.shows_crt(&terminal))
    };
    assert_eq!(shown("{}"), (false, true));
    assert_eq!(shown(r#"{"crtEffect": "auto"}"#), (false, true));
    assert_eq!(shown(r#"{"crtEffect": "on"}"#), (true, true));
    assert_eq!(shown(r#"{"crtEffect": false}"#), (false, false));
    let mut s = Settings::default();
    s.read(r#"{"crtEffect": true}"#);
    assert_eq!(s.crt, Crt::On);
}

#[test]
fn every_shape_of_the_cursor_is_chosen_by_name() {
    let shape = Setting::find("cursorShape").expect("cursorShape");
    for (name, expected) in
        [("block", CursorShape::Block), ("underline", CursorShape::Underline), ("bar", CursorShape::Bar)]
    {
        let mut s = Settings { cursor_shape: CursorShape::Block, ..Settings::default() };
        assert_eq!(s.read(&format!(r#"{{"cursorShape": "{name}"}}"#)), [""; 0]);
        assert_eq!((s.cursor_shape, shape.get(&s)), (expected, json!(name)));
    }
    assert_eq!(Settings::default().read(r#"{"cursorShape": "x"}"#).len(), 1);
    assert_eq!(shape.command, "cursor-shape");
}

#[test]
fn some_choices_have_their_own_command() {
    let of = |key: &str, choice| Setting::find(key).expect(key).shortcut(choice);
    assert_eq!(of("theme", "nord").as_deref(), Some("nord-theme"));
    assert_eq!(of("cursorVfx", "Light Particle").as_deref(), Some("set-cursor-vfx-light-particle"));
    assert_eq!(of("crtEffect", "on"), None);
    assert_eq!(of("lineWrapping", "on"), None);
}

#[test]
fn every_item_has_its_own_names() {
    let mut names = BTreeSet::new();
    for s in Setting::all() {
        assert!(names.insert(s.key), "{}", s.key);
        assert!(names.insert(s.command) || s.command == s.key, "{}", s.command);
        assert_eq!(Setting::find(s.key).map(|f| f.key), Some(s.key));
        for command in [format!("set-{}", s.command), format!("get-{}", s.command)] {
            assert_eq!(Setting::of_command(&command).map(|f| f.key), Some(s.key));
        }
        assert!(s.toggles.is_empty() || s.is_flag(), "{}", s.key);
        assert!(s.toggles.iter().all(|t| Setting::of_command(t).is_some_and(|f| f.key == s.key)));
    }
    assert!(Setting::of_command("set-mark-command").is_none());
}

#[test]
fn what_is_shown_can_be_typed_back() {
    let mut changed = Settings::default();
    let json = r#"{"fontFamily": "JetBrains Mono, Consolas", "mozcProfileDir": "/tmp/a b", "tabWidth": 8,
        "theme": "gruvbox", "killRegionDwim": true, "displayDateTimeFormat": "HH:mm ",
        "agentServers": {"Mine": "\"a b\" --x; y", "default": "z"},
        "agentTrustedFolders": ["/work;old", " /b ", "[c]"], "gitTrustedRepositories": ["/a", "/b c"]}"#;
    assert_eq!(changed.read(json), [""; 0]);
    for settings in [Settings::default(), changed] {
        for s in Setting::all() {
            let value = s.get(&settings);
            assert_eq!(s.parse(&s.show(&value)).as_ref(), Ok(&value), "{}", s.key);
            let mut copy = Settings::default();
            assert_eq!(s.set(&mut copy, &value), Some(()), "{}", s.key);
            assert_eq!(s.get(&copy), value);
        }
    }
}

/// 書体を選んでいなければ、elecxzy と同じ並び。空も `default` も、それに戻す。
#[test]
fn the_standard_fonts_are_those_of_elecxzy() {
    let elecxzy =
        r#""JetBrains Mono", "Noto Sans JP", "BIZ UDGothic", "Meiryo", "Yu Gothic", Consolas, monospace"#;
    let standard = Settings::default().fonts;
    assert_eq!(settings::font_names(elecxzy), standard);
    let font = Setting::find("fontFamily").expect("fontFamily");
    for typed in ["", " ", "default", ",", elecxzy] {
        let mut s = Settings { fonts: vec!["Arial".into()], ..Settings::default() };
        font.set(&mut s, &font.parse(typed).expect(typed)).expect(typed);
        assert_eq!(s.fonts, standard, "{typed}");
        let mut s = Settings { fonts: vec!["Arial".into()], ..Settings::default() };
        font.set(&mut s, &typed.into()).expect(typed);
        assert_eq!(s.fonts, standard, "ファイルに書いた {typed}");
    }
    assert_eq!(settings::font_names(&font.show(&font.standard())), standard, "見せたものを打ち直せる");
}

#[test]
fn wrong_input_is_explained() {
    let error = |key: &str, typed: &str| Setting::find(key).expect(key).parse(typed).expect_err("error");
    assert_eq!(error("tabWidth", "x"), "Invalid number: x");
    assert_eq!(error("tabWidth", "0"), "Value must be at least 1");
    assert_eq!(error("tabWidth", "17"), "Value must be at most 16");
    assert_eq!(error("fontSize", "7"), "Value must be at least 8");
    assert_eq!(error("autoFillMode", "maybe"), "Invalid value: maybe. Use on/off.");
    assert_eq!(error("displayDateTimeFormat", " "), "Type a value");
    assert_eq!(error("japaneseInputMethod", "x"), "Use one of os, mozc");
}

fn any_value() -> impl Strategy<Value = Value> {
    prop_oneof![
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        (0..100_i64).prop_map(Value::from),
        ".{0,12}".prop_map(Value::from),
        Just(json!(null)),
        Just(json!([1])),
        prop::collection::vec("[a ;/\\[]{0,3}", 0..3).prop_map(Value::from),
        prop::collection::btree_map(" ?a?", " ?a?", 0..3).prop_map(|lines| json!(lines)),
    ]
}

proptest! {
    #[test]
    fn a_value_is_taken_whole_or_not_at_all(value in any_value(), typed in ".{0,8}") {
        for s in Setting::all() {
            let mut settings = Settings::default();
            if s.set(&mut settings, &value).is_none() {
                prop_assert_eq!(&settings, &Settings::default());
            }
            let kept = s.get(&settings);
            prop_assert_eq!(s.parse(&s.show(&kept)), Ok(kept), "{}", s.key);
            // 打ち込めた値は、必ず入る
            if let Ok(value) = s.parse(&typed) {
                prop_assert!(s.set(&mut settings, &value).is_some(), "{} {typed:?}", s.key);
            }
        }
    }
}

#[test]
fn values_step_up_and_down() {
    let step = |key: &str, value: serde_json::Value, forward| {
        settings::Setting::find(key).expect(key).step(&value, forward)
    };
    assert_eq!(step("tabWidth", 4.into(), true), Some(5.into()));
    assert_eq!(step("tabWidth", 1.into(), false), Some(1.into()), "端で止まる");
    assert_eq!(step("autoSave", true.into(), true), Some(false.into()));
    assert_eq!(step("crtEffect", "auto".into(), false), Some("off".into()), "一回りする");
    assert_eq!(step("crtEffect", "off".into(), true), Some("auto".into()));
    assert_eq!(step("fontFamily", "".into(), true), None);
    for setting in settings::Setting::all() {
        let standard = setting.standard();
        for forward in [true, false] {
            let next = setting.step(&standard, forward);
            let mut settings = settings::Settings::default();
            assert!(next.is_none_or(|v| setting.set(&mut settings, &v).is_some()), "{}", setting.key);
        }
    }
}

/// 名前と起動する行の組。JSON で打ち、JSON で見せる。
#[test]
fn agents_are_written_as_names_and_lines() {
    let setting = Setting::find("agentServers").expect("a setting");
    let mut settings = Settings::default();
    assert!(settings.agents.is_empty());
    setting.set(&mut settings, &json!({ "Mine": "mine --acp" })).expect("a value");
    assert_eq!(settings.agents["Mine"], "mine --acp");
    for wrong in [json!("mine"), json!(["mine"]), json!({ "Mine": 1 })] {
        assert!(setting.set(&mut settings, &wrong).is_none(), "{wrong}");
    }
    // 名前の無いものは選べず、行の無いものは起こせない
    for wrong in
        [json!({ "": "mine" }), json!({ " ": "mine" }), json!({ "Mine": "" }), json!({ "A": "a", "B": " " })]
    {
        assert!(setting.set(&mut settings, &wrong).is_none(), "{wrong}");
        assert!(setting.parse(&wrong.to_string()).is_err(), "{wrong}");
    }
    assert_eq!(
        settings.agents,
        [("Mine".to_owned(), "mine --acp".to_owned())].into(),
        "断った値は、入れない"
    );

    assert_eq!(setting.parse(r#" {"Mine": "a; b"} "#), Ok(json!({ "Mine": "a; b" })));
    assert_eq!(setting.show(&json!({ "Mine": "a; b" })), r#"{"Mine":"a; b"}"#);
    assert_eq!((setting.parse("default"), setting.show(&json!({}))), (Ok(json!({})), "default".into()));
    for wrong in ["mine --acp", "[]", "{", ""] {
        assert_eq!(
            setting.parse(wrong),
            Err(r#"Write it as {"name": "command line"}"#.to_owned()),
            "{wrong}"
        );
    }
}

/// 使う人が選ぶまで、どのフォルダでもエージェントを働かせない。
#[test]
fn an_agent_is_named_but_trusted_nowhere() {
    let standard = |key: &str| Setting::find(key).expect(key).standard();
    assert_eq!(standard("agent"), json!("Claude"));
    assert_eq!(standard("agentTrustedFolders"), json!([]));
    assert_eq!(standard("agentServers"), json!({}));
}

/// 区切りの文字を名前に含むフォルダを、2 つのフォルダに分けて信頼しない。
#[test]
fn folders_are_written_with_marks_between() {
    let setting = Setting::find("agentTrustedFolders").expect("a setting");
    assert_eq!(setting.show(&json!(["/a", "/b c"])), "/a; /b c");
    assert_eq!(setting.parse("/a; /b c;"), Ok(json!(["/a", "/b c"])));
    assert_eq!(setting.show(&json!(["/work;old"])), r#"["/work;old"]"#);
    assert_eq!(setting.parse(r#"["/work;old"]"#), Ok(json!(["/work;old"])));
    let mut settings = Settings::default();
    for wrong in [json!([""]), json!([" "]), json!("/a")] {
        assert!(setting.set(&mut settings, &wrong).is_none(), "{wrong}");
    }
}

/// 1 つの書き間違いで、正しいものまで失わない。どれが悪く、どう書くかを伝える。
#[test]
fn one_bad_agent_does_not_hide_the_others() {
    let mut settings = Settings::default();
    let told = settings.read(r#"{"agentServers": {"Mine": "mine --acp", "Zed": {"command": "x"}, "": "y"}}"#);
    assert_eq!(settings.agents, [("Mine".to_owned(), "mine --acp".to_owned())].into());
    let how = r#"Write it as {"name": "command line"}"#;
    let expected = ["Zed", ""].map(|name| format!("\"{name}\" of \"agentServers\" is ignored. {how}"));
    assert_eq!(told, expected);
}
