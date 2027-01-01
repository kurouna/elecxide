//! git の書くものを読む。git は動かさず、ディスクにも触らない。

mod diff;
mod head;
mod log;
mod operation;
pub mod safety;
mod status;

pub use diff::{DiffLine, LineKind, diff_lines};
pub use head::{Head, gitdir};
pub use log::{Commit, FileChange, LOG_FORMAT, commits, file_changes};
pub use operation::{Operation, Step, is_missing, reason};
pub use status::{Change, Entry, Status};
