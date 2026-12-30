//! 元: elecxzy `keybinds/{UserKeybindsLoader,DefaultKeyMap,CommandRegistry}.test.ts`

use editor::{Chord, Keymap, Keymaps, LAYERS, Layer, Lookup};
use testkit::{DEFAULT_KEYMAP, Harness};

fn keys(s: &str) -> Vec<Chord> {
    Chord::parse_sequence(s).expect("keys")
}

#[test]
fn every_default_key_runs_an_existing_command() {
    let h = Harness::default();
    let maps = Keymaps::from_json(DEFAULT_KEYMAP).expect("json");
    let mut names = LAYERS.iter().map(|l| l.0).collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(maps.names().collect::<Vec<_>>(), names, "使われない層も、キーの無い層も無い");
    for &layer in LAYERS {
        for (k, command) in maps.layer(layer).iter() {
            assert!(h.editor.commands().get(command).is_some(), "{k:?} {command}");
        }
    }
}

#[test]
fn no_default_key_hides_another() {
    // 短いキー列に割り当てると、それで始まる長いキー列は消える。書いた数と残った数を比べる
    let written = DEFAULT_KEYMAP.lines().filter(|l| l.contains("\": \"")).count();
    let maps = Keymaps::from_json(DEFAULT_KEYMAP).expect("json");
    let kept: usize = LAYERS.iter().map(|l| maps.layer(*l).iter().count()).sum();
    assert_eq!(kept, written);
}

#[test]
fn commands_are_described() {
    let h = Harness::default();
    for c in h.editor.commands().iter() {
        assert!(!c.doc.is_empty() && !c.doc.ends_with('.') && c.doc.len() <= 70, "{}: {}", c.name, c.doc);
    }
}

#[test]
fn sequences_and_prefixes() {
    let mut map = Keymap::default();
    map.bind(keys("C-x C-f"), "a");
    assert_eq!(map.lookup(&keys("C-x")), Lookup::Prefix);
    assert_eq!(map.lookup(&keys("C-x C-f")), Lookup::Command("a"));
    assert_eq!(map.lookup(&keys("C-x C-g")), Lookup::Unbound);
    map.bind(keys("C-x"), "b");
    assert_eq!(map.lookup(&keys("C-x C-f")), Lookup::Unbound);
    map.bind(keys("C-x a"), "c");
    assert_eq!(map.lookup(&keys("C-x")), Lookup::Prefix);
}

#[test]
fn user_bindings() {
    let mut maps = Keymaps::from_json(DEFAULT_KEYMAP).expect("json");
    let known = |c: &str| c == "save-buffer" || c == "undo";
    let errors = maps.apply_user(
        r#"{"\\C-s": "save-buffer", "C-x C-r": "", "F5": "undo", "S-1": "undo", "C-q": "nope", "C-t": 3}"#,
        known,
    );
    let global = maps.layer(Layer::GLOBAL);
    assert_eq!(global.lookup(&keys("C-s")), Lookup::Command("save-buffer"));
    assert_eq!(global.lookup(&keys("C-x C-r")), Lookup::Unbound);
    assert_eq!(global.lookup(&keys("F5")), Lookup::Command("undo"));
    assert_eq!(global.lookup(&keys("C-q")), Lookup::Command("quoted-insert"));
    assert_eq!(
        errors,
        [
            "keybinds.json: invalid key sequence(s): \"S-1\"",
            "keybinds.json: value must be a string for key(s): \"C-t\"",
        ]
    );
    assert_eq!(maps.unknown().as_deref(), Some("keybinds.json: unknown command(s): nope"));
    assert!(maps.apply_user("{", known)[0].starts_with("keybinds.json: invalid JSON ("));
    assert_eq!(maps.apply_user("[]", known), ["keybinds.json: top-level must be an object"]);
}

#[test]
fn where_is() {
    let mut h = Harness::new("|");
    h.keys("M-x").type_text("where-is").keys("Enter").type_text("undo").keys("Enter");
    assert_eq!(h.message(), "undo is on C-/, C-_, C-x u");
}

/// 今のバッファだけで効くキーも、そこで効くとおりに答える。
#[test]
fn where_is_knows_the_keys_of_this_buffer() {
    let mut h = Harness::new("|a\nb");
    let ask = |h: &mut Harness, name: &str| {
        h.keys("M-x").type_text("where-is").keys("Enter").type_text(name).keys("Enter");
        h.message().to_owned()
    };
    assert_eq!(ask(&mut h, "diff-next-difference"), "diff-next-difference is not on any key");
    h.write("a.txt", "a");
    h.write("b.txt", "b");
    let path = |name: &str| testkit::root().join(name).to_string_lossy().into_owned();
    h.execute("diff", &[&path("a.txt"), &path("b.txt")]);
    assert_eq!(ask(&mut h, "diff-next-difference"), "diff-next-difference is on Space, n");
    // サイドバーが `C-f` を取るので、そこでは文字を進まない
    h.keys("C-c s");
    assert_eq!(ask(&mut h, "forward-char"), "forward-char is not on any key");
}
