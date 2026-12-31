//! 起動したときの案内。
//! 元: elecxzy `keybinds/STARTUP.docs.test.ts`, `utils/startupScreen.test.ts`

use editor::{Action, Input, Keymaps};
use settings::Settings;
use testkit::{DEFAULT_KEYMAP, Harness};

const PAGE: &str = include_str!("../../../../assets/about/about.html");

/// 案内を見せたところ。
fn shown() -> Harness {
    let mut h = Harness::default();
    h.command("about-elecxide");
    h.settle();
    h
}

fn text(h: &Harness) -> String {
    h.editor.buffer().text().to_string()
}

/// `mark` の後ろの名前。`end` まで。
fn names(mark: &str, end: char) -> impl Iterator<Item = &str> {
    PAGE.split(mark).skip(1).filter_map(move |rest| Some(rest.split_once(end)?.0))
}

#[test]
fn every_command_on_the_page_exists() {
    let h = Harness::default();
    let commands: Vec<_> = names("{{key:", '}').chain(names("\"command:", '"')).collect();
    assert!(commands.len() > 40, "{}", commands.len());
    for name in commands {
        assert!(h.editor.commands().get(name).is_some(), "{name}");
    }
}

#[test]
fn the_page_shows_the_keys_and_the_version() {
    let h = shown();
    assert_eq!(h.editor.buffer().name, "*elecxide*");
    let text = text(&h);
    assert!(!text.contains("{{") && !text.contains("}}"), "{text}");
    assert!(text.contains(&format!("elecxide {}", constants::VERSION)));
    assert!(text.contains("C-x C-f\tOpen a file\tファイルを開く"), "{text}");
    assert!(text.contains("M-x about-elecxide shows"), "割り当てが無ければ、M-x から");
    let form = h.frame().windows.remove(0);
    assert_eq!(form.pictures.len(), 1, "見出しの絵");
}

/// キーを割り当て直していれば、案内もそのとおりに出す。
#[test]
fn the_keys_are_those_of_the_user() {
    let mut h = Harness::default();
    let mut keymaps = Keymaps::from_json(DEFAULT_KEYMAP).expect("keymap");
    let json = r#"{ "C-x C-f": "", "M-<": "find-file" }"#;
    let problems = keymaps.apply_user(json, |_| true);
    assert_eq!(problems, Vec::<String>::new());
    h.editor.set_keymaps(keymaps);
    h.command("about-elecxide");
    h.settle();
    assert!(text(&h).contains("M-<\tOpen a file"), "{}", text(&h));
}

#[test]
fn a_link_runs_its_command() {
    let mut h = shown();
    let at = text(&h).find("Split top and bottom").expect("link");
    let _ = h.send(Input::Press { window: Some(h.window()), action: Action::Follow(at) });
    assert_eq!(h.frame().windows.len(), 2);
    // キーでも同じ
    h.keys("C-x 1 M-< C-s").type_text("Split left").keys("Enter Enter");
    assert_eq!(h.frame().windows.len(), 2);
}

/// ほかの HTML に書いてあっても、コマンドは動かない。
#[test]
fn a_page_of_someone_else_cannot_run_commands() {
    let mut h = Harness::default();
    h.write("a.html", "<a href=\"command:split-window-below\">x</a>");
    h.editor.open(testkit::root().join("a.html"));
    h.settle();
    h.keys("C-c v");
    h.settle();
    h.keys("Enter");
    assert_eq!(h.frame().windows.len(), 1);
    assert_eq!(h.message(), "Not opened: command:split-window-below");
}

#[test]
fn it_is_shown_at_the_start_unless_something_is_there() {
    let start = |mut h: Harness| {
        h.editor.show_startup();
        h.settle();
        h.editor.buffer().name.clone()
    };
    assert_eq!(start(Harness::default()), "*elecxide*");
    let off = Settings { show_startup_screen: false, ..Settings::default() };
    assert_eq!(start(Harness::with_settings(off)), "*scratch*");
    let mut typed = Harness::default();
    typed.type_text("x");
    assert_eq!(start(typed), "*scratch*");
    let mut opened = Harness::default();
    opened.write("a.txt", "a");
    opened.editor.open(testkit::root().join("a.txt"));
    opened.settle();
    assert_eq!(start(opened), "a.txt");
}

#[test]
fn asking_again_uses_the_same_buffer_and_q_leaves() {
    let mut h = shown();
    let count = h.editor.buffers().count();
    h.command("about-elecxide");
    h.settle();
    assert_eq!(h.editor.buffers().count(), count);
    h.keys("q");
    assert_eq!(h.editor.buffer().name, "*scratch*");
}
