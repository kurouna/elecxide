//! 本物の実行ファイルが、自分の写しとして働くことを確かめる。

mod diagram;
#[cfg(windows)]
mod interrupt;
#[cfg(windows)]
mod real;
#[cfg(windows)]
mod resource;
