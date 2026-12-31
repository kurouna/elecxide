//! 元: elecxzy `utils/mozc/{routing,MozcController}.test.ts`、`electron/main/MozcService.integration.test.ts`

use std::io;
use std::path::PathBuf;

use editor::{Chord, Input, Preedit};
use host::input_method::{Composer, Engine, Mozc, Reply, Routed};

/// ローマ字を打つと `[abc]` と変換中になり、`enter` で確定する。
#[derive(Debug, Default)]
struct Fake {
    typed: String,
    sent: Vec<String>,
}

impl Engine for Fake {
    fn send(&mut self, key: &str) -> io::Result<Reply> {
        self.sent.push(key.into());
        let mut committed = String::new();
        match key {
            "enter" => committed = std::mem::take(&mut self.typed),
            "escape" => self.typed.clear(),
            "f9" => return Err(io::ErrorKind::BrokenPipe.into()),
            "49" if self.typed.is_empty() => return Ok(Reply::default()),
            key => self.typed.extend(key.parse::<u8>().ok().map(char::from)),
        }
        let preedit = Preedit { text: self.typed.clone(), ..Preedit::default() };
        Ok(Reply { consumed: true, committed, preedit })
    }
}

fn on() -> Composer<Fake> {
    let mut c = Composer::new(Fake::default());
    c.toggle().expect("toggle");
    c
}

fn press(c: &mut Composer<Fake>, key: &str) -> (String, bool) {
    let Routed { inputs, pass } = c.key(Chord::parse(key).expect("key")).expect("reply");
    let show = |i: &Input| match i {
        Input::Text(s) => format!("+{s}"),
        Input::Preedit(p) => format!("[{}]", p.text),
        other => panic!("{other:?}"),
    };
    (inputs.iter().map(show).collect(), pass)
}

#[test]
fn everything_passes_while_off() {
    let mut c = Composer::new(Fake::default());
    assert_eq!(press(&mut c, "a"), (String::new(), true));
}

#[test]
fn letters_compose_and_enter_commits() {
    let mut c = on();
    assert_eq!(press(&mut c, "a"), ("[a]".into(), false));
    assert_eq!(press(&mut c, "b"), ("[ab]".into(), false));
    assert_eq!(press(&mut c, "Enter"), ("+ab[]".into(), false));
    // 変換中でなければ、改行もカーソルの移動も編集器のもの
    assert_eq!(press(&mut c, "Enter"), (String::new(), true));
    assert_eq!(press(&mut c, "C-f"), (String::new(), true));
}

#[test]
fn a_command_key_commits_first() {
    let mut c = on();
    press(&mut c, "a");
    assert_eq!(press(&mut c, "C-a"), ("+a[]".into(), true));
}

#[test]
fn cancelling_drops_what_was_typed() {
    let mut c = on();
    press(&mut c, "a");
    assert_eq!(press(&mut c, "C-g"), ("[]".into(), false));
    assert_eq!(press(&mut c, "C-g"), (String::new(), true));
}

#[test]
fn a_key_the_engine_ignores_goes_to_the_editor() {
    assert_eq!(press(&mut on(), "1"), (String::new(), true));
}

#[test]
fn turning_off_commits() {
    let mut c = on();
    press(&mut c, "a");
    assert_eq!(c.toggle().expect("toggle").len(), 2);
    assert!(!c.is_on());
}

#[test]
fn a_dead_engine_is_an_error() {
    let mut c = on();
    press(&mut c, "a");
    assert!(c.key(Chord::parse("F9").expect("key")).is_err());
}

/// 本物の helper。`ELECXIDE_MOZC_HELPER` に実行ファイルの場所を入れたときだけ動かす。
#[test]
fn the_real_helper_converts() {
    let Some(helper) = std::env::var_os("ELECXIDE_MOZC_HELPER").map(PathBuf::from) else {
        return eprintln!("ELECXIDE_MOZC_HELPER is not set; skipped");
    };
    let profile = tempfile::tempdir().expect("profile");
    let mut c = Composer::new(Mozc::start(&helper, profile.path()).expect("start"));
    c.toggle().expect("toggle");
    let mut last = Vec::new();
    for key in ["n", "i", "h", "o", "n", "g", "o"] {
        last = c.key(Chord::parse(key).expect("key")).expect("reply").inputs;
    }
    assert!(matches!(&last[..], [Input::Preedit(p)] if p.text == "にほんご"), "{last:?}");
    let space = Chord::parse("Space").expect("key");
    c.key(space).expect("reply");
    let shown = c.key(space).expect("reply").inputs;
    assert!(
        matches!(&shown[..], [Input::Preedit(p)] if p.candidates.len() > 1 && p.selected == Some(1) && p.target.is_some()),
        "{shown:?}"
    );
    let done = c.key(Chord::parse("Enter").expect("key")).expect("reply").inputs;
    assert!(
        matches!(&done[..], [Input::Text(t), Input::Preedit(p)] if !t.is_empty() && p.text.is_empty()),
        "{done:?}"
    );
}

#[test]
fn a_profile_folder_is_required() {
    assert!(Mozc::start(&PathBuf::from("none"), &PathBuf::from("relative")).is_err());
}
