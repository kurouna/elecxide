//! 紹介の動画のもとを撮る。見えない画面で本物の elecxide を動かし、描いたものと字幕を時刻と一緒に書き出す。
//! 元: elecxzy `test/e2e/demo/intro-demo.mjs`
//!
//! 動かし方は `docs/DEMO.md`。動画にするのは `scripts/demo` の仕事。

#[cfg(windows)]
mod film;
#[cfg(windows)]
mod project;
#[cfg(windows)]
mod scenes;

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1).map(std::path::PathBuf::from);
    let (Some(program), Some(folder), Some(out)) = (args.next(), args.next(), args.next()) else {
        return Err(std::io::Error::other(
            "demo <elecxide.exe> <題材を作るフォルダ> <書き出すフォルダ> [場面…]",
        ));
    };
    let wanted: Vec<_> = args.map(|name| name.to_string_lossy().into_owned()).collect();
    let [program, folder, out] = [program, folder, out].map(std::path::absolute);
    let (program, folder, out) = (program?, folder?, out?);
    let config = project::make(&folder)?;
    std::env::set_current_dir(&folder)?;
    let mut film = film::Film::start(&program, &config, &out)?;
    scenes::play(&mut film, &wanted)?;
    film.finish()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows だけで動く");
}
