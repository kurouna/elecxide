use super::{is_skipped, start};

const MOZC: &str = r#", "japaneseInputMethod": "mozc""#;

/// 標準の配色 `classic` の、今の一致の色。
const MATCH: u32 = 0x00f0_c040;

/// 置いていなければ飛ばす。`host` の試験と同じく、`ELECXIDE_REQUIRE_MOZC` があれば落ちる。
fn has_mozc() -> bool {
    let has = !host::bundled::helpers(env!("CARGO_BIN_EXE_elecxide").as_ref()).is_empty();
    let is_needed = std::env::var_os("ELECXIDE_REQUIRE_MOZC").is_some();
    assert!(has || !is_needed, "Mozc が無い。`python scripts/fetch-mozc.py` で置く");
    if !has {
        eprintln!("skipped: no Mozc here");
    }
    has
}

/// 同梱の Mozc が、設定で選ぶだけで動く。
#[test]
fn the_bundled_mozc_converts_and_leaves() {
    if is_skipped() || !has_mozc() {
        return;
    }
    let mut app = start("mozc", MOZC, "");
    app.keys("C-\\").type_text("kisha").keys("Space Enter");
    let text = app.saved();
    let is_kanji = |c: char| ('一'..='龠').contains(&c);
    assert!(!text.is_empty() && text.chars().all(is_kanji), "{text}");
    assert!(app.actor.usage().expect("usage").0 > 1, "Mozc は別のプロセス");
    assert!(app.dir.path().join("config/mozc").is_dir(), "学習は、設定のフォルダに置く");
    app.keys("C-\\").type_text("a").saved();
    app.keys("C-x C-c");
    app.ends();
}

#[test]
fn romaji_finds_kanji() {
    if is_skipped() || !has_mozc() {
        return;
    }
    let mut app = start("migemo", "", "最初の行\n次は記者の話\n");
    app.keys("C-s").type_text("kisha");
    app.until("候補が届き、一致した所に色が付く", |app| {
        app.actor.picture().expect("picture").pixels.contains(&MATCH)
    });
    app.keys("Enter").type_text("X");
    assert_eq!(app.saved(), "最初の行\n次は記者Xの話\n");
}

/// Mozc が落ちても、起こし直せば、また変換できる。
#[test]
fn a_mozc_that_died_can_be_started_again() {
    if is_skipped() || !has_mozc() {
        return;
    }
    let mut app = start("mozc-died", MOZC, "");
    app.keys("C-\\").type_text("kisha").keys("Space Enter");
    let text = app.saved();
    assert!(app.actor.kill_children().expect("kill") > 0);
    app.type_text("a");
    app.run("mozc-restart");
    // 1 度保存する。変わった印が前から出ていると、後の変換を待たずに保存を待ってしまう
    app.keys("C-a C-k");
    assert_eq!(app.saved(), "");
    app.keys("C-\\").type_text("kisha").keys("Space Enter");
    assert_eq!(app.saved(), text);
}
