//! 元: `utils/diff/diff.test.ts`、`utils/diff/applyHunk.test.ts`。

mod comparison;
mod copy;
mod hunks;
mod pairs;

use compare::Hunk;

fn hunk(old: std::ops::Range<usize>, new: std::ops::Range<usize>) -> Hunk {
    Hunk { old, new }
}
