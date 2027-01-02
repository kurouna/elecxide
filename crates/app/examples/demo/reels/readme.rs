//! README に載せる絵。1 つの場面が 1 枚。

use std::io;

use super::{Reel, open};
use crate::film::Film;

/// 画面の高さいっぱい。
const ALL: usize = usize::MAX;

pub(super) const REEL: Reel = Reel {
    name: "readme",
    opening: ["elecxide", "Pictures for the README", "README に載せる絵"],
    size: (960, 560),
    font_size: 15,
    state: "{}",
    needs_log: false,
    setup: |_| Ok(()),
    scenes: &[
        ("welcome", welcome),
        ("windows", windows),
        ("commands", commands),
        ("settings", settings),
        ("overview", overview),
        ("preview", preview),
        ("compare", compare),
        ("japanese", japanese),
    ],
};

/// 会話を読めるよう、右のサイドバーだけを広げて撮る。
pub(super) const AGENT: Reel = Reel {
    name: "readme-agent",
    state: r#"{ "panelWidths": [0.25, 0.4] }"#,
    scenes: &[("agent", agent)],
    ..REEL
};

/// 起動した時の案内。
fn welcome(f: &mut Film) -> io::Result<()> {
    f.still("welcome", ALL)
}

/// 左に 1 つ、右に 2 つ。
fn windows(f: &mut Film) -> io::Result<()> {
    open(f, "README.md")?;
    open(f, "index.html")?;
    f.quietly("C-x 3 C-x o")?;
    open(f, "src/scale.rs")?;
    f.quietly("C-x 2 C-x o")?;
    switch_to(f, "README.md")?;
    f.quietly("C-x * q")?;
    f.write("sqrt(2) * 440")?;
    f.still("windows", ALL)?;
    f.quietly("C-g C-x 1")?;
    switch_to(f, "index.html")
}

fn switch_to(f: &mut Film, buffer: &str) -> io::Result<()> {
    f.keys("C-x b")?;
    f.write(buffer)?;
    f.quietly("Enter")
}

fn commands(f: &mut Film) -> io::Result<()> {
    open(f, "src/scale.rs")?;
    f.keys("M-x")?;
    f.write("buffer")?;
    f.still("commands", ALL)?;
    f.keys("C-g")?;
    close(f)
}

fn settings(f: &mut Film) -> io::Result<()> {
    open(f, "src/scale.rs")?;
    f.keys("C-c s")?;
    f.still("settings", ALL)?;
    f.quietly("q")?;
    close(f)
}

/// 左にファイルのツリー、右にアウトライン。
fn overview(f: &mut Film) -> io::Result<()> {
    open(f, "src/scale.rs")?;
    // 留めてから、本文に戻る
    for panel in ["C-c w", "C-c o"] {
        f.keys(panel)?;
        f.wait(500)?;
        f.quietly("s q")?;
    }
    f.quietly("C-n C-n C-n C-n")?;
    f.still("overview", ALL)?;
    for panel in ["C-c o", "C-c w"] {
        f.keys(panel)?;
        f.quietly("s q")?;
    }
    close(f)
}

fn preview(f: &mut Film) -> io::Result<()> {
    open(f, "README.md")?;
    f.keys("C-c v")?;
    f.wait(2500)?;
    f.still("preview", ALL)?;
    f.quietly("q")?;
    close(f)
}

fn compare(f: &mut Film) -> io::Result<()> {
    f.keys("C-c g")?;
    // 一覧が届くのを待つ
    f.wait(1000)?;
    f.quietly("M-< C-s")?;
    f.write("scale")?;
    f.quietly("Enter Enter")?;
    f.wait(1500)?;
    f.still("compare", ALL)?;
    f.quietly("q")
}

fn japanese(f: &mut Film) -> io::Result<()> {
    switch_to(f, "*scratch*")?;
    f.keys("C-\\")?;
    for line in ["kyouhayoitenkidesu.", "gogohadenshadeikimasu."] {
        f.write(line)?;
        f.wait(400)?;
        f.quietly("Space Enter Enter")?;
    }
    f.write("kishanokishagakishadekishasuru")?;
    f.wait(500)?;
    f.quietly("Space Space")?;
    f.still("japanese", ALL)?;
    f.keys("Enter")?;
    // 次の場面で、ファイルの名前を打てるように
    f.keys("C-\\")
}

/// 見本のエージェント (`scripts/demo/agent.py`) に、1 つ直してもらう。
fn agent(f: &mut Film) -> io::Result<()> {
    open(f, "src/scale.rs")?;
    f.keys("C-c i")?;
    f.wait(800)?;
    // このフォルダを触らせてよいか
    f.write("y")?;
    f.wait(2500)?;
    f.write("Tune src/scale.rs back to 440 Hz")?;
    f.keys("Enter")?;
    f.wait(2500)?;
    // 次の依頼を書きかける。打てば、ファイルを読み直した知らせも消える
    f.write("Now add a test")?;
    f.still("agent", ALL)
}

/// 閉じて、次に開くファイルを探す所を、題材のフォルダに戻す。
fn close(f: &mut Film) -> io::Result<()> {
    f.quietly("C-x k Enter")
}
