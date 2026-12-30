//! git の書くものを読む。git は動かさず、ディスクにも触らない。

mod head;
mod log;
mod status;

pub use head::{Head, gitdir};
pub use log::{Commit, FileChange, LOG_FORMAT, commits, file_changes};
pub use status::{Change, Entry, Status};
