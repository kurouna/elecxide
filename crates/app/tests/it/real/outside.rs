use super::{LINE, is_skipped, start};

#[test]
fn a_change_made_outside_is_shown() {
    if is_skipped() {
        return;
    }
    let mut app = start("changes", "", "one\n");
    let before = app.ink();
    let more = format!("one\n{}\n", "M".repeat(20));
    std::fs::write(app.dir.path().join("a.txt"), &more).expect("write");
    app.until("読み直して描く", |app| app.ink() > before + LINE);
    app.keys("M-> x");
    assert_eq!(app.saved(), more + "x");
}

#[test]
fn a_program_runs_and_its_output_comes_back() {
    if is_skipped() {
        return;
    }
    let mut app = start("shell", "", "");
    app.keys("C-u M-!").type_text("echo from outside").keys("Enter");
    app.until("出力", |app| app.actor.title().starts_with('●'));
    assert_eq!(app.saved().trim_end(), "from outside");
}

/// OS の画面が出ている間も、描いて応える。選ばずに閉じれば、続きを打てる。
#[test]
fn the_file_dialog_opens_and_closes() {
    if is_skipped() {
        return;
    }
    let mut app = start("dialog", "", "");
    app.keys("C-x M-f");
    app.until("ファイルを選ぶ画面", |app| app.actor.cancel_dialog());
    app.until("閉じる", |app| !app.actor.cancel_dialog());
    app.type_text("x");
    assert_eq!(app.saved(), "x");
}
