//! 部品の組み立てだけを行う。
#![windows_subsystem = "windows"]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::exit;

use host::worker::preview::apart::{DRAW, serve};
use host::{Arguments, Paths};

/// 引数を読めなかった、という終わり方。
const BAD_ARGUMENTS: i32 = 2;

fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.next_if(|arg| arg == platform::INTERRUPT).is_some() {
        let id = args.next().and_then(|id| id.to_str()?.parse().ok());
        exit(i32::from(!id.is_some_and(platform::send_interrupt)));
    }
    if args.next_if(|arg| arg == DRAW).is_some() {
        exit(serve(&args.next().unwrap_or_default().to_string_lossy()));
    }
    match prepared(args) {
        // 隠れたまま動いているものがあれば、もう 1 つ起こさずに、それを出す
        Ok((paths, files)) if files.is_empty() && platform::summon(&paths.config) => {}
        Ok((paths, files)) => ui_gpui::run(paths, files),
        Err(reason) => {
            platform::alarm(&reason);
            exit(BAD_ARGUMENTS);
        }
    }
}

fn prepared(args: impl Iterator<Item = OsString>) -> Result<(Paths, Vec<PathBuf>), String> {
    let Arguments { config, files } = Arguments::read(args)?;
    let home = platform::home_dir();
    let current = std::env::current_dir().ok().or(home.clone());
    let current = current.ok_or("Neither the current folder nor the home folder is known")?;
    let config = config.map(|dir| current.join(dir)).or_else(platform::config_dir);
    let config = config.ok_or("The home folder is unknown: start with --config-dir <folder>")?;
    let home = home.unwrap_or_else(|| config.clone());
    let program = std::env::current_exe().ok();
    let helpers = program.as_deref().map(host::bundled::helpers).unwrap_or_default();
    Ok((Paths { config, home, current, program, helpers }, files))
}
