//! 元: elecxzy `keybinds/ConfigCommands.test.ts`、`utils/minibufferUtils.test.ts`

use editor::{Effect, Input, Store};
use serde_json::{Value, json};
use settings::{Setting, Settings};
use testkit::{Harness, WIDE_FONT};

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

/// 選んだ配色と、書き残された配色。
fn theme(h: &Harness) -> (&str, Vec<Value>) {
    (&h.editor.settings().theme, remembered(h).into_iter().map(|(_, value)| value).collect())
}

#[test]
fn a_theme_is_shown_while_choosing() {
    let mut h = Harness::new("|");
    h.command("set-theme");
    assert_eq!(theme(&h), ("slate-dark", vec![]), "今の配色を選んだ所から始まる");
    h.keys("Down");
    assert_eq!(theme(&h), ("slate-light", vec![]));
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
    for (key, name) in [("1", "Light Particle"), ("2", "Cyber Trace"), ("3", "Elenyan"), ("0", "off")] {
        h.keys(&format!("C-c {key}"));
        assert_eq!(
            (h.message(), &*h.editor.settings().cursor_vfx),
            (&*format!("Cursor VFX set to {name}"), name)
        );
    }
    h.command("set-cursor-vfx").type_text("cyber").keys("Enter");
    assert_eq!(h.editor.settings().cursor_vfx, "Cyber Trace");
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
    assert_eq!(theme(&h).0, "slate-dark");
}

#[test]
fn installed_fonts_are_offered() {
    let mut h = Harness::new("|");
    h.command("set-default-font").type_text("beta").keys("Down");
    assert_eq!(h.editor.settings().fonts, ["Beta Mono"], "選ぶだけで見える");
    h.keys("Enter");
    assert_eq!(
        (h.message(), &h.editor.settings().fonts[..]),
        ("Default font set to Beta Mono", &["Beta Mono".to_owned()][..])
    );
    h.command("set-default-font").type_text("Mine, Alpha Mono").keys("Enter");
    assert_eq!(h.editor.settings().fonts, ["Mine", "Alpha Mono"]);
    h.command("set-default-font").type_text("default").keys("Enter");
    assert_eq!(h.editor.settings().fonts, [""; 0]);
}

#[test]
fn a_buffer_can_have_its_own_font() {
    let mut h = Harness::new(&format!("|{}\nnext", "a".repeat(100)));
    h.editor.configure(Settings { line_wrapping: true, ..Settings::default() });
    let _ = h.send(Input::Resize { width: 84., height: 26., line_height: 1. });
    h.keys("C-x 2");
    h.command("get-font");
    assert_eq!(h.message(), "Buffer font: default (Default)");
    h.command("set-font").type_text("beta").keys("Down Enter");
    assert_eq!(h.message(), "Buffer font set to \"Beta Mono\"");
    let shape = |h: &Harness| {
        let windows = h.frame().windows;
        windows.iter().map(|w| (w.fonts.join(","), w.gutter, w.rows[0].text.len())).collect::<Vec<_>>()
    };
    let wide = (WIDE_FONT.to_owned(), 2., 38);
    assert_eq!(shape(&h), [wide.clone(), wide.clone()], "倍の幅の文字は半分で折り返す");
    let window = h.window();
    let _ = h.send(Input::Click { window, x: 8.5, y: 0.5, extend: false, clicks: 1 });
    assert_eq!(h.editor.view().cursor(), 3);

    h.open("other.txt", &format!("|{}", "b".repeat(100)));
    assert_eq!(shape(&h).iter().filter(|w| **w == wide).count(), 1, "ほかのバッファは元のまま");
    h.command("set-font").type_text("beta").keys("Down Enter");
    h.command("set-font").keys("Enter");
    assert_eq!(h.message(), "Buffer font reset to default");
}

#[test]
fn the_version_is_told() {
    let mut h = Harness::default();
    h.command("version");
    assert!(h.message().ends_with(env!("CARGO_PKG_VERSION")), "{}", h.message());
}
