//! 元: elecxzy `keybinds/{UserKeybindsLoader,DefaultKeyMap,CommandRegistry}.test.ts`

use editor::{Chord, Keymap, Keymaps, LAYERS, Layer, Lookup};
use proptest::prelude::*;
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

/// 端末と同じで、`C-m` は `Enter`。シェルや一覧で、改行を入れるキーになってしまわない。
#[test]
fn control_m_is_enter() {
    let maps = Keymaps::from_json(DEFAULT_KEYMAP).expect("json");
    for &layer in LAYERS {
        let stack = [Layer::GLOBAL, layer];
        let found = |key: &str| maps.lookup(&stack, &keys(key));
        assert_eq!(found("C-m"), found("Enter"), "{layer:?}");
    }
    // 割り当てがあれば、そちら
    let maps =
        Keymaps::from_json(r#"{"global": {"Enter": "a", "C-m": "b"}, "x": {"Enter": "c", "C-m": "d"}}"#);
    let maps = maps.expect("json");
    let found = |stack: &[Layer]| maps.lookup(stack, &keys("C-m")).0;
    assert_eq!(found(&[Layer::GLOBAL]), Lookup::Command("b"));
    assert_eq!(found(&[Layer::GLOBAL, Layer("x")]), Lookup::Command("d"));
    // 使う人が消したものを、戻さない
    let mut maps = Keymaps::from_json(DEFAULT_KEYMAP).expect("json");
    assert!(maps.apply_user(r#"{"C-m": ""}"#, |_| true).is_empty());
    assert_eq!(maps.lookup(&[Layer::GLOBAL], &keys("C-m")).0, Lookup::Unbound);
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

/// 名前は重ならず、使える字だけ。説明は大文字で始まり、余分な空白が無い。
#[test]
fn names_and_descriptions_keep_to_one_form() {
    let h = Harness::default();
    let mut names = std::collections::BTreeSet::new();
    for c in h.editor.commands().iter() {
        assert!(names.insert(c.name), "{}", c.name);
        let is_fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-+".contains(c);
        assert!(c.name.chars().all(is_fine), "{}", c.name);
        assert!(!c.doc.starts_with(|first: char| first.is_ascii_lowercase()), "{}: {}", c.name, c.doc);
        assert!(c.doc.trim() == c.doc && !c.doc.contains("  ") && c.doc.is_ascii(), "{}: {}", c.name, c.doc);
    }
}

/// 読めないものを知らせ、読めるものは使う。1 つの誤りで、ほかのキーは失われない。
#[test]
fn a_damaged_file_of_keys_loses_only_what_is_wrong() {
    for (json, problems) in [
        ("", 1),
        ("null", 1),
        (r#""a""#, 1),
        (r#"{"": "undo"}"#, 1),
        (r#"{" ": "undo"}"#, 1),
        (r#"{"C-": "undo"}"#, 1),
        (r#"{"C-x C-": "undo"}"#, 1),
        (r#"{"F5": null}"#, 1),
        (r#"{"F5": ["undo"]}"#, 1),
        (r#"{"F5": {"a": "b"}}"#, 1),
        ("{}", 0),
    ] {
        let mut maps = Keymaps::from_json(DEFAULT_KEYMAP).expect("json");
        let errors = maps.apply_user(json, |_| true);
        assert_eq!(errors.len(), problems, "{json}: {errors:?}");
        let found = maps.layer(Layer::GLOBAL).lookup(&keys("C-x C-s"));
        assert_eq!(found, Lookup::Command("save-buffer"), "{json}");
    }
}

proptest! {
    /// どんな文字のキーを書いても落ちず、よいキーは使える。
    #[test]
    fn any_key_written_by_hand_is_survived(
        written in prop::collection::vec(("[CMS\\-a-zA-Z0-9 <>\u{3042}]{0,8}|(C-|M-|S-){0,3}[a-z ]{0,3}", "[a-z-]{0,6}"), 0..6),
    ) {
        let pairs: serde_json::Map<_, _> =
            written.iter().map(|(k, v)| (k.clone(), v.clone().into())).chain([("F9".into(), "undo".into())]).collect();
        let mut maps = Keymaps::from_json(DEFAULT_KEYMAP).expect("json");
        maps.apply_user(&serde_json::Value::from(pairs).to_string(), |_| true);
        prop_assert_eq!(maps.layer(Layer::GLOBAL).lookup(&keys("F9")), Lookup::Command("undo"));
    }
}
