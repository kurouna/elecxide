//! 図は、別のプロセスで描く。描く道具が落ちても、終わらなくても、編集器は困らない。

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use constants::preview::DIAGRAM_TIMEOUT;
use document::{Draw, Fault, Ink, Picture};
use host::process::control::Control;
use host::worker::preview::apart::Apart;
use host::worker::preview::figures::load;
use style::Color;

fn draw(source: &str, control: &Control) -> Result<Picture, Fault> {
    let ink = Ink {
        background: Color(0x1e1e_2eff),
        foreground: Color(0xcdd6_f4ff),
        is_dark: true,
        font: "MS Gothic".into(),
        size: 14.,
    };
    let program = Path::new(env!("CARGO_BIN_EXE_elecxide"));
    Apart { program: Some(program), control, limit: DIAGRAM_TIMEOUT }.draw("mermaid", source, &ink)
}

/// 線の多い図。描く道具では、何十秒も終わらない。
fn dense() -> String {
    let line = |i: usize| format!("n{}-->n{}\n", i * 7 % 60, i * 13 % 61);
    "flowchart TD\n".to_owned() + &(0..2000).map(line).collect::<String>()
}

#[test]
fn a_diagram_comes_back_from_the_copy() {
    let picture = draw("flowchart LR\n A[開始] --> B", &Control::default()).expect("a picture");
    let svg = String::from_utf8(load(&picture).expect("bytes")).expect("utf-8");
    assert!(svg.contains("開始") && svg.contains("#1e1e2e") && svg.contains("MS Gothic"), "{svg}");
    let Err(Fault::Source(reason)) = draw("nonsense", &Control::default()) else { panic!("誤りになる") };
    assert!(reason.starts_with("Mermaid: "), "{reason}");
}

/// 入れ子が深いと、描く道具のスタックが溢れる。混んでいると溢れる前に時間が切れるが、どちらでも、続けて描ける。
///
/// 落ちた写しをどう伝えるかは、`host` の `preview.rs` が確かめる。
#[test]
fn a_crash_ends_only_the_copy() {
    let deep = "[".repeat(30_000) + &"]".repeat(30_000);
    let fault = draw(&format!("%%{{init: {deep}}}%%\nflowchart LR\n A-->B"), &Control::default());
    let is_told = match &fault {
        Err(Fault::Engine(why)) => why.contains("crashed"),
        Err(Fault::Source(why)) => why.contains("Too complex"),
        Ok(_) => false,
    };
    assert!(is_told, "{fault:?}");
    assert!(draw("flowchart LR\n A --> B", &Control::default()).is_ok());
}

#[test]
fn an_endless_drawing_is_given_up() {
    let start = Instant::now();
    // 直すまで同じ結果になるので、書いた人の誤りとして覚えておく
    assert!(matches!(draw(&dense(), &Control::default()), Err(Fault::Source(_))));
    assert!(start.elapsed() < DIAGRAM_TIMEOUT + Duration::from_secs(5), "{:?}", start.elapsed());
}

/// 打ち直したら、前の図を待たない。
#[test]
fn a_stopped_drawing_ends_at_once() {
    let control = Arc::new(Control::default());
    let stop = control.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        stop.stop();
    });
    let start = Instant::now();
    assert!(matches!(draw(&dense(), &control), Err(Fault::Engine(_))));
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
}
