//! 動画ごとの筋書き。1 本が 1 つのモジュール。

mod cursor;
mod intro;
mod readme;
mod star_cat;

use std::io;

use crate::film::Film;

/// 動画の大きさ。
const FULL: (usize, usize) = (1280, 620);

type Scene = fn(&mut Film) -> io::Result<()>;

/// 1 本の動画。
pub struct Reel {
    pub name: &'static str,
    /// 初めの札。大きい字、英語、日本語。
    opening: [&'static str; 3],
    /// 撮る大きさ。動画では、この下に字幕の帯が付く。
    pub size: (usize, usize),
    pub font_size: u32,
    /// 前に閉じたときの `state.json`。サイドバーの幅を決められる。
    pub state: &'static str,
    /// 題材に、大きなログが要る。
    pub needs_log: bool,
    /// 初めの札の裏で済ませる支度。
    setup: Scene,
    /// 名前を渡せば、その場面だけを撮る。
    scenes: &'static [(&'static str, Scene)],
}

/// 初めのものが、選ばなかったときの 1 本。
pub const REELS: &[Reel] = &[intro::REEL, cursor::REEL, star_cat::REEL, readme::REEL, readme::AGENT];

impl Reel {
    /// 知らない場面の名前があれば、断る。題材を作る前に呼ぶ。
    pub fn check(&self, wanted: &[String]) -> io::Result<()> {
        let names: Vec<_> = self.scenes.iter().map(|(name, _)| *name).collect();
        match wanted.iter().find(|w| !names.contains(&w.as_str())) {
            None => Ok(()),
            Some(unknown) => {
                let reels: Vec<_> = REELS.iter().map(|reel| reel.name).collect();
                Err(io::Error::other(format!(
                    "{unknown} が無い。動画は {}、{} の場面は {}",
                    reels.join(" "),
                    self.name,
                    names.join(" ")
                )))
            }
        }
    }

    pub fn play(&self, f: &mut Film, wanted: &[String]) -> io::Result<()> {
        f.card(&self.opening)?;
        (self.setup)(f)?;
        f.wait(2800)?;
        f.card(&[])?;
        for (name, scene) in self.scenes {
            if wanted.is_empty() || wanted.iter().any(|w| w == name) {
                scene(f)?;
            }
        }
        f.card(&[
            "elecxide",
            "github.com/kurouna/elecxide",
            "Open source (MIT) — 開発中 / work in progress",
        ])?;
        f.wait(3500)
    }
}

/// ファイルを開き、題に出るまで待つ。
fn open(f: &mut Film, name: &str) -> io::Result<()> {
    f.keys("C-x C-f")?;
    f.write(name)?;
    f.wait(200)?;
    f.keys("Enter")?;
    f.until_title(name.rsplit('/').next().unwrap_or(name))
}

/// 星のファイルだけを、ペイン 1 つで開く。
fn open_night(f: &mut Film) -> io::Result<()> {
    open(f, "src/night.rs")?;
    f.quietly("C-x 1")
}
