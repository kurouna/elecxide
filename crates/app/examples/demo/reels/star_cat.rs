//! 猫を出すのは `choose`。場面を選んで撮るときは、一緒に渡す。
//!
//! 星空の猫。選び方、走る、跳ぶ、渡る、座る、眠る。

use std::io;
use std::time::Duration;

use constants::effects::DOZE_AFTER;

use super::{FULL, Reel};
use crate::film::Film;

pub(super) const REEL: Reel = Reel {
    name: "star-cat",
    opening: ["elecxide", "A cat made of the night sky", "カーソルのそばに、星空の猫"],
    size: FULL,
    font_size: 23,
    state: "{}",
    needs_log: false,
    setup: |f| {
        super::open_night(f)?;
        f.click((560, ROW))
    },
    scenes: &[("choose", choose), ("run", run), ("leap", leap), ("warp", warp), ("sleep", sleep)],
};

/// 押す所は、画面の倍率が 100% のときの画素。2 つ目の星の行と、その端。
const ROW: i16 = 121;
const LEFT: i16 = 330;
const RIGHT: i16 = 980;

fn choose(f: &mut Film) -> io::Result<()> {
    f.say("Say hello to Elenyan, cat number four", "エレニャンに、4 匹目の仲間")?;
    f.keys("C-u 4")?;
    f.wait(300)?;
    f.command("set-cursor-vfx")?;
    f.wait(300)?;
    f.write("Elenyan")?;
    f.wait(1200)?;
    f.keys("Enter")?;
    f.wait(1800)
}

fn run(f: &mut Film) -> io::Result<()> {
    f.say("Its fur is a window: the stars drift as it runs", "毛皮は夜空への窓。走ると、奥の星が流れる")?;
    for x in [RIGHT, LEFT, RIGHT] {
        f.click((x, ROW))?;
        f.wait(1700)?;
    }
    f.say("It walks along while you write", "書いている間は、そばを付いて歩く")?;
    f.click((1000, 431))?;
    f.wait(700)?;
    f.write(" // brighter is lower")?;
    f.wait(900)
}

fn leap(f: &mut Film) -> io::Result<()> {
    f.say("It leaps from line to line", "行をまたぐときは、跳ぶ")?;
    for place in [(900, 293), (620, 431), (800, 224), (200, ROW)] {
        f.click(place)?;
        f.wait(1000)?;
    }
    Ok(())
}

fn warp(f: &mut Film) -> io::Result<()> {
    f.say("Far away, it crosses as stardust", "遠くへは、星屑になって渡る")?;
    // 星屑になるのは、行の高さの 21 倍より遠いときだけ
    for place in [(1100, 86), (160, 431), (1100, 155)] {
        f.click(place)?;
        f.wait(1700)?;
    }
    Ok(())
}

fn sleep(f: &mut Film) -> io::Result<()> {
    f.say("Keep it waiting, and it sits by your cursor", "待たせると、そばに座って瞬きをする")?;
    f.click((1000, 293))?;
    f.wait(5200)?;
    f.say("Three minutes later… a crescent moon", "3 分たつと… 三日月になって眠る")?;
    f.skip(DOZE_AFTER - Duration::from_secs(6))?;
    f.wait(6500)?;
    f.say("It wakes up when you write", "書き始めると、目を覚ます")?;
    f.write(" // good morning")?;
    f.wait(900)?;
    f.click((560, ROW))?;
    f.wait(2200)
}
