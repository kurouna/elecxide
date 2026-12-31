//! 本物の実行ファイルが、自分の写しとして働くことを確かめる。

mod diagram;
#[cfg(windows)]
mod interrupt;
#[cfg(windows)]
mod real;
// 絵と版の情報を入れるのは、MSVC で組み立てるときだけ (`build.rs`)
#[cfg(all(windows, target_env = "msvc"))]
mod resource;
