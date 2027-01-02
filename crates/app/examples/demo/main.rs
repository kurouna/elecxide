//! 紹介の動画のもとを撮る。見えない画面で本物の elecxide を動かし、描いたものと字幕を時刻と一緒に書き出す。
//! 元: elecxzy `test/e2e/demo/intro-demo.mjs`
//!
//! 動かし方は `docs/DEMO.md`。動画にするのは `scripts/demo` の仕事。

#[cfg(windows)]
mod film;
#[cfg(windows)]
mod project;
#[cfg(windows)]
mod reels;

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1).map(std::path::PathBuf::from);
    let (Some(program), Some(folder), Some(out)) = (args.next(), args.next(), args.next()) else {
        return Err(std::io::Error::other(
            "demo <elecxide.exe> <題材を作るフォルダ> <書き出すフォルダ> [動画] [場面…]",
        ));
    };
    let mut wanted: Vec<_> = args.map(|name| name.to_string_lossy().into_owned()).collect();
    let named = wanted.first().and_then(|name| reels::REELS.iter().find(|reel| reel.name == name));
    if named.is_some() {
        wanted.remove(0);
    }
    let reel = named.unwrap_or(&reels::REELS[0]);
    let [program, folder, out] = [program, folder, out].map(std::path::absolute);
    let (program, folder, out) = (program?, folder?, out?);
    reel.check(&wanted)?;
    // 題材の親をホームにして、もう一度自分を動かす。画面のパスが `~` から始まり、短くなる
    const HOME: &str = "USERPROFILE";
    let home = folder.parent().unwrap_or(&folder);
    if std::env::var_os(HOME).is_none_or(|now| now != home) {
        project::check(&folder)?;
        let mut again = std::process::Command::new(std::env::current_exe()?);
        let done = again.args(std::env::args_os().skip(1)).env(HOME, home).status()?;
        return if done.success() { Ok(()) } else { Err(std::io::Error::other("撮れなかった")) };
    }
    let config = project::make(&folder, reel)?;
    std::env::set_current_dir(&folder)?;
    let mut film = film::Film::start(&program, &config, &out, reel.size)?;
    reel.play(&mut film, &wanted)?;
    film.finish()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows だけで動く");
}
