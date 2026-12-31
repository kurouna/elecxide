//! 元: elecxzy `keybinds/InfoCommands.test.ts`

use std::time::Duration;

use settings::Settings;
use testkit::Harness;

#[test]
fn the_version_is_told() {
    let mut h = Harness::default();
    h.command("version");
    assert!(h.message().ends_with(env!("CARGO_PKG_VERSION")), "{}", h.message());
}

#[test]
fn the_uptime_is_spelled_out() {
    let (minute, hour, day) = (60, 3600, 86400);
    for (seconds, told) in [
        (0, "0 seconds"),
        (1, "1 second"),
        (minute, "1 minute, 0 seconds"),
        (hour + 2, "1 hour, 0 minutes, 2 seconds"),
        (day * 2 + minute, "2 days, 0 hours, 1 minute, 0 seconds"),
        (day * 365, "1 year, 0 days, 0 hours, 0 minutes, 0 seconds"),
    ] {
        for command in ["elecxide-uptime", "emacs-uptime"] {
            let mut h = Harness::default();
            h.host.uptime = Duration::from_millis(seconds * 1000 + 999);
            h.command(command);
            assert_eq!(h.message(), told);
        }
    }
}

#[test]
fn the_license_is_shown_with_those_of_the_parts() {
    let mut h = Harness::new("|a");
    h.write("NOTICES", "third party words");
    h.command("license").keys("C-x o");
    assert_eq!(h.editor.buffer().name, "*License*");
    let text = h.text();
    assert!(text.starts_with("MIT License") && text.ends_with("third party words"), "{text}");
    assert!(h.editor.buffer().read_only);
    h.keys("q");
    assert_eq!(h.state(), "|a");

    let mut h = Harness::new("|a");
    h.command("license").keys("C-x o");
    assert!(h.text().ends_with("LICENSES-THIRD-PARTY.txt cannot be read."), "自分の分は、いつも見せる");

    let mut h = Harness::with_environment(Settings::default(), |env| env.notices = None);
    h.command("license").keys("C-x o");
    assert!(
        h.text().starts_with("MIT License") && h.text().contains("LICENSES-THIRD-PARTY.txt is missing"),
        "{}",
        h.text()
    );
}

#[test]
fn how_the_buffer_is_written_is_told() {
    let mut h = Harness::new("|a");
    h.command("get-encoding");
    assert_eq!(h.message(), "Encoding: utf-8");
    h.command("get-line-terminator");
    assert_eq!(h.message(), "Line terminator: LF");
    h.execute("set-line-terminator", &["CRLF"]).command("get-line-terminator");
    assert_eq!(h.message(), "Line terminator: CRLF");
}
