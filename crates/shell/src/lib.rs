//! 外のプログラムとのやり取りの、計算だけの部分。プロセスにも画面にも触らない。

mod incoming;
mod outcome;
mod prompt;

pub use incoming::{Added, Incoming};
pub use outcome::{End, Errors, Ran, Shown};
pub use prompt::{is_over, prompt};
