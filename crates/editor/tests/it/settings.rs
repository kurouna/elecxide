//! 元: elecxzy `keybinds/ConfigCommands.test.ts`、`utils/minibufferUtils.test.ts`

use editor::{Effect, Options, Setting, Store};
use serde_json::{Value, json};
use testkit::Harness;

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
    assert_eq!(h.editor.prompt().expect("prompt").0, "Electric Pair Mode (on/off) (default off): ");
    h.type_text("maybe").keys("Enter");
    assert!(h.editor.prompt().is_some(), "誤りなら閉じない");
    h.keys("C-a C-k").type_text("yes").keys("Enter");
    assert_eq!((h.message(), h.editor.options().electric_pair), ("Electric Pair Mode: on", true));
    h.command("get-electric-pair-mode");
    assert_eq!(h.message(), "Electric Pair Mode: on");
    h.command("electric-pair-mode");
    assert_eq!((h.message(), h.editor.options().electric_pair), ("electric-pair-mode disabled", false));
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
    assert_eq!((h.message(), h.editor.options().tab_width), ("Tab width set to 8", 8));
    h.command("set-tab-width").keys("Enter");
    assert_eq!(h.editor.options().tab_width, 8, "何も打たなければ今のまま");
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
    let options = Options::default();
    let sets =
        h.editor.commands().iter().filter(|c| c.name.starts_with("set-") && c.name != "set-mark-command");
    assert!(sets.count() >= 17);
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
    assert!(!h.editor.options().font_lock);
}
