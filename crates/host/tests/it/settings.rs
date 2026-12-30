//! 元: elecxzy `electron/main/ConfigService.test.ts`、`config/ConfigSchema.test.ts`

use editor::Face;
use host::{InputMethod, Settings, Theme};

#[test]
fn known_items_are_read() {
    let (s, problems) = Settings::parse(
        r#"{"tabWidth": 2, "lineNumberMode": true, "fontSize": 16, "japaneseInputMethod": "mozc",
            "fontFamily": "\"JetBrains Mono\", 'Meiryo', Consolas", "mozcHelperPath": "", "futureOption": [1]}"#,
    );
    assert_eq!(problems, [""; 0]);
    assert_eq!((s.options.tab_width, s.options.line_numbers, s.font_size), (2, true, 16.));
    assert_eq!(s.fonts, ["JetBrains Mono", "Meiryo", "Consolas"]);
    assert_eq!((s.input_method, s.mozc_helper), (InputMethod::Mozc, None));
}

#[test]
fn bad_values_keep_the_default_and_are_reported() {
    let (s, problems) = Settings::parse(r#"{"tabWidth": 0, "fontSize": "big", "japaneseInputMethod": "x"}"#);
    assert_eq!(s, Settings::default());
    assert_eq!(problems.len(), 3);
    assert_eq!(problems[0], "config.json: invalid value for \"tabWidth\": 0");
    assert_eq!(Settings::parse("[]").1, ["config.json: top-level must be an object"]);
    assert!(Settings::parse("{").1[0].starts_with("config.json: invalid JSON"));
}

#[test]
fn built_in_themes_are_complete() {
    for name in Theme::names() {
        let (theme, problem) = Theme::named(name);
        assert_eq!(problem, None);
        assert_ne!(theme, Theme::default(), "{name} が読めない");
        for face in [Face::Region, Face::Match, Face::CurrentMatch, Face::Paren, Face::Selected] {
            assert!(theme.style(face).background.is_some(), "{name} {face:?}");
        }
    }
    assert_eq!(Theme::named("nope").1.as_deref(), Some("Unknown theme: nope"));
}

#[test]
fn mistakes_in_a_theme_are_explained() {
    let json = include_str!("../../../../assets/themes/slate-dark.json");
    let error = |from: &str, to: &str| Theme::parse(&json.replace(from, to)).expect_err("error");
    assert_eq!(error("\"cursor\"", "\"x\""), "missing or invalid color: ui.cursor");
    assert_eq!(error("\"comment\"", "\"commnet\""), "unknown face: commnet");
    assert_eq!(error("#7d8a97", "gray"), "invalid color: faces.comment.color");
}
