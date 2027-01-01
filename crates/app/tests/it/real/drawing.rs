use std::time::Duration;

use super::{App, GROUND, LINE, MODE_LINE, is_skipped, start};

/// 左端の列の色を、上から見て、続く数とともに並べる。文字は左端に掛からない。
fn bands(app: &App) -> Vec<(u32, usize)> {
    let picture = app.actor.picture().expect("picture");
    let mut bands: Vec<(u32, usize)> = Vec::new();
    for row in picture.pixels.chunks(picture.width.max(1)) {
        match bands.last_mut() {
            Some((color, n)) if *color == row[0] => *n += 1,
            _ => bands.push((row[0], 1)),
        }
    }
    bands
}

fn is_laid_out(app: &App) -> bool {
    matches!(bands(app)[..], [(GROUND, body), (MODE_LINE, line), (GROUND, echo)] if body > line && echo >= line / 2)
}

#[test]
fn the_window_is_drawn_and_follows_its_size() {
    if is_skipped() {
        return;
    }
    let mut app = start("drawing", "", "");
    app.until("本文、モードライン、エコー行", |app| is_laid_out(app));
    let before = app.ink();
    app.type_text(&"M".repeat(20));
    app.until("打った文字", |app| app.ink() > before + LINE);

    for (width, height) in [(640, 400), (1200, 700)] {
        app.actor.resize(width, height).expect("resize");
        app.until("新しい大きさ", |app| {
            let picture = app.actor.picture().expect("picture");
            // 枠の分だけ小さい
            picture.width.abs_diff(width as usize) < 40 && is_laid_out(app)
        });
    }
}

/// 1 行目の右端。
fn right_end(app: &App) -> usize {
    let picture = app.actor.picture().expect("picture");
    let rows = picture.pixels.chunks(picture.width.max(1)).take(picture.height / 2);
    rows.filter_map(|row| row.iter().rposition(|color| *color != GROUND)).max().unwrap_or(0)
}

/// 書体を選ばなければ、入れていない PC でも同梱の JetBrains Mono で描く。半角は Consolas より 1 割ほど広い。
#[test]
fn the_bundled_font_is_used_at_first() {
    if is_skipped() {
        return;
    }
    let content = format!("{}\n", "M".repeat(60));
    let fonts = [("font-standard", ""), ("font-consolas", r#", "fontFamily": "Consolas""#)];
    let [standard, consolas] = fonts.map(|(name, settings)| {
        let mut app = start(name, settings, &content);
        app.until("本文", |app| app.ink() > LINE);
        right_end(&app)
    });
    assert!(standard > consolas + consolas / 20, "{standard} {consolas}");
}

/// 何もしない 3 秒の間に使ってよい CPU の時間。
const IDLE: Duration = Duration::from_millis(150);

/// `with_tree` の一覧の中の、選んでいない行の、名前より右。画面の倍率が 2 倍までなら、どれかの行に当たる。
const ON_A_ROW: (i16, i16) = (150, 160);

/// ファイルツリーを出し、いちばん上の行を選ぶ。
fn with_tree(name: &str) -> App {
    let mut app = start(name, "", "text\n");
    for n in 0..20 {
        std::fs::write(app.dir.path().join(n.to_string()), "").expect("file");
    }
    app.keys("C-c w");
    app.keys("M-<");
    app
}

fn ground_of_the_row(app: &App) -> u32 {
    let picture = app.actor.picture().expect("picture");
    picture.pixels[ON_A_ROW.1 as usize * picture.width + ON_A_ROW.0 as usize]
}

/// ポインタの下の行は薄く光り、出て行けば戻る。動いた知らせは、出て行ったときには来ない。
#[test]
fn the_row_under_the_pointer_lights_up_until_it_leaves() {
    if is_skipped() {
        return;
    }
    let mut app = with_tree("pointer");
    app.until("一覧の地", |app| ground_of_the_row(app) == GROUND);
    app.until("光る", |app| {
        // 何度か写す間、動かし続ける
        let is_lit = || (0..5).any(|_| ground_of_the_row(app) != GROUND);
        app.actor.while_pointing(ON_A_ROW.0, ON_A_ROW.1, is_lit)
    });
    app.until("戻る", |app| ground_of_the_row(app) == GROUND);
}

/// 落ち着いた後の、3 秒の間に使う CPU の時間。
fn idle_cost(app: &App) -> Duration {
    std::thread::sleep(Duration::from_secs(2));
    let used = || app.actor.usage().expect("usage").1;
    let before = used();
    std::thread::sleep(Duration::from_secs(3));
    used() - before
}

/// 打っていない間は、カーソルのまたたきのほかに CPU を使わない。
#[test]
fn doing_nothing_costs_nothing() {
    if is_skipped() {
        return;
    }
    let mut app = start("idle", "", "text\n");
    app.type_text("x");
    let spent = idle_cost(&app);
    assert!(spent < IDLE, "3 秒の間に {spent:?}");
}

/// 滑らかに動くカーソルも、着いたら描き直さない。
#[test]
fn a_smooth_cursor_costs_nothing_once_it_has_arrived() {
    if is_skipped() {
        return;
    }
    let mut app = start("idle-smooth", r#", "smoothCursor": true"#, "text\n");
    app.type_text("x");
    let spent = idle_cost(&app);
    assert!(spent < IDLE, "3 秒の間に {spent:?}");
}

/// 座っている星空の猫は、まばたきのときだけ描き直す。
#[test]
fn a_waiting_cat_costs_nothing() {
    if is_skipped() {
        return;
    }
    let mut app = start("idle-cat", r#", "cursorVfx": "Elenyan", "elenyanVariant": 4"#, "text\n");
    app.type_text("x");
    let spent = idle_cost(&app);
    assert!(spent < IDLE, "3 秒の間に {spent:?}");
}

/// サイドバーを出し、ポインタを動かした後も同じ。
#[test]
fn a_sidebar_costs_nothing_when_idle() {
    if is_skipped() {
        return;
    }
    let mut app = with_tree("idle-sidebar");
    app.actor.point(ON_A_ROW.0, ON_A_ROW.1).expect("point");
    let spent = idle_cost(&app);
    assert!(spent < IDLE, "3 秒の間に {spent:?}");
}
