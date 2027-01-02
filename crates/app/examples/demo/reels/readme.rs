//! README に載せる絵。1 つの場面が 1 枚。

use std::io;

use super::{Reel, open, open_night};
use crate::film::Film;

/// 画面の高さいっぱい。
const ALL: usize = usize::MAX;

pub(super) const REEL: Reel = Reel {
    name: "readme",
    opening: ["elecxide", "Pictures for the README", "README に載せる絵"],
    font_size: 15,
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

/// 起動した時の案内。
fn welcome(f: &mut Film) -> io::Result<()> {
    f.still("welcome", ALL)
}

/// 左に 2 つ、右に 3 つ。
fn windows(f: &mut Film) -> io::Result<()> {
    open(f, "README.md")?;
    open(f, "index.html")?;
    f.quietly("C-x 3 C-x 2 C-x o")?;
    switch_to(f, "README.md")?;
    f.quietly("C-x o")?;
    open(f, "src/night.rs")?;
    f.quietly("C-x 2 C-x o")?;
    open(f, "scale.rs")?;
    f.quietly("C-x 2 C-x o")?;
    switch_to(f, "index.html")?;
    // 一覧は、左上のペインに出る
    f.quietly("C-x C-b")?;
    f.wait(500)?;
    f.quietly("C-x * q")?;
    f.write("sqrt(2) * 440")?;
    f.still("windows", ALL)?;
    f.quietly("C-g")?;
    f.quietly("C-x 1")?;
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
    open_night(f)?;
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
    f.write("kishanokishagakishadekishasuru")?;
    f.wait(500)?;
    f.quietly("Space Space")?;
    f.still("japanese", 260)?;
    f.keys("Enter")
}

/// 閉じて、次に開くファイルを探す所を、題材のフォルダに戻す。
fn close(f: &mut Film) -> io::Result<()> {
    f.quietly("C-x k Enter")
}
