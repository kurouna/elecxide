//! 図を、別のプロセスに描かせる。写しの代わりに、決まった終わり方をするものを起こす。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use constants::preview::MAX_DIAGRAM_BYTES;
use document::{Draw, Fault, Ink, Picture};
use host::process::control::Control;
use host::worker::preview::apart::Apart;
use style::Color;

fn draw(program: Option<&Path>, source: &str) -> Result<Picture, Fault> {
    draw_within(crate::LIMIT, program, source)
}

fn draw_within(limit: Duration, program: Option<&Path>, source: &str) -> Result<Picture, Fault> {
    let (background, foreground) = (Color(0xff), Color(0xffff_ffff));
    let ink = Ink { background, foreground, is_dark: true, font: String::new(), size: 14. };
    Apart { program, control: &Control::default(), limit }.draw("mermaid", source, &ink)
}

/// `says` を書いて `code` で終わる。
fn stand_in(dir: &Path, says: &str, code: i32) -> PathBuf {
    let name = dir.join(format!("copy{code}{}.cmd", says.len()));
    let script = match (cfg!(windows), says) {
        (true, "") => format!("@exit {code}\r\n"),
        (true, says) => format!("@echo {says}\r\n@exit {code}\r\n"),
        (false, says) => format!("#!/bin/sh\nprintf '{says}'\nexit {code}\n"),
    };
    std::fs::write(&name, script).expect("write");
    #[cfg(unix)]
    std::fs::set_permissions(&name, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("mode");
    name
}

/// 写しがどう終わっても、読める理由になる。写しの落ちた図は、次に見せるときにもう 1 度試す。
#[test]
fn every_end_of_the_copy_has_a_reason() {
    let dir = tempfile::tempdir().expect("temp dir");
    let end = |says: &str, code| match draw(Some(&stand_in(dir.path(), says, code)), "graph LR") {
        Err(Fault::Source(why)) => format!("source {}", why.trim()),
        Err(Fault::Engine(why)) => format!("engine {}", why.trim()),
        Ok(picture) => panic!("{picture:?}"),
    };
    assert_eq!(end("line 3", 1), "source line 3");
    assert_eq!(end("no font", 2), "engine no font");
    assert_eq!(end("text", 0), "engine Cannot draw mermaid: the picture was unreadable");
    // スタックが溢れたときの番号など
    for code in [3, 101, if cfg!(windows) { -1_073_741_571 } else { 134 }] {
        assert_eq!(end("", code), "engine Cannot draw mermaid: the engine crashed", "{code}");
    }
    for code in [1, 2] {
        assert_eq!(end("", code), "engine Cannot draw mermaid: the engine stopped", "{code}");
    }
    let Err(Fault::Engine(why)) = draw(None, "graph LR") else { panic!("描く写しが無い") };
    assert_eq!(why, "Cannot draw mermaid: this program was not found");
    assert!(matches!(draw(Some(&dir.path().join("none")), "graph LR"), Err(Fault::Engine(_))));
}

/// 決めた時間で諦める。直すまで同じなので、書いた人の誤り。
#[test]
fn a_drawing_that_takes_too_long_is_given_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let name = dir.path().join("endless.cmd");
    let seconds = crate::ENDLESS;
    let script = if cfg!(windows) {
        format!("@ping -n {seconds} 127.0.0.1 >nul\r\n")
    } else {
        format!("#!/bin/sh\nsleep {seconds}\n")
    };
    std::fs::write(&name, script).expect("write");
    #[cfg(unix)]
    std::fs::set_permissions(&name, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("mode");
    let started = Instant::now();
    let drawn = draw_within(Duration::from_millis(300), Some(&name), "graph LR");
    assert!(matches!(&drawn, Err(Fault::Source(why)) if why == "Too complex to draw mermaid"), "{drawn:?}");
    assert!(started.elapsed() < crate::LIMIT, "{:?}", started.elapsed());
}

/// 大きすぎるものは、写しを起こす前に断る。直すまで同じなので、書いた人の誤り。
#[test]
fn too_large_a_diagram_starts_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = stand_in(dir.path(), "started", 1);
    let drawn = |len: usize| draw(Some(&program), &"a".repeat(len));
    let expected = format!("Too large to draw: {} bytes", MAX_DIAGRAM_BYTES + 1);
    assert_eq!(drawn(MAX_DIAGRAM_BYTES + 1), Err(Fault::Source(expected)));
    assert!(matches!(drawn(MAX_DIAGRAM_BYTES), Err(Fault::Source(why)) if why.trim() == "started"));
}
