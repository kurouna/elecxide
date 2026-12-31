//! 動いている間に使える量。

use constants::plugin::{MAX_MEMORY_BYTES, MAX_TABLE_ELEMENTS, MAX_TABLES};
use wasmtime::{ResourceLimiter, Result, bail};

/// 越えそうになったら、増やす前に止める。断るだけだと、プラグインが落ちたわけが分からない。
pub(crate) struct Bounds;

impl ResourceLimiter for Bounds {
    fn memory_growing(&mut self, _: usize, desired: usize, _: Option<usize>) -> Result<bool> {
        if desired > MAX_MEMORY_BYTES {
            bail!("It needs more than {} MB of memory", MAX_MEMORY_BYTES >> 20);
        }
        Ok(true)
    }

    fn table_growing(&mut self, _: usize, desired: usize, _: Option<usize>) -> Result<bool> {
        if desired > MAX_TABLE_ELEMENTS {
            bail!("It needs a table of more than {MAX_TABLE_ELEMENTS} elements");
        }
        Ok(true)
    }

    // 1 つの呼び出しに要るのは、1 つのインスタンスと 1 つのメモリだけ
    fn instances(&self) -> usize {
        1
    }

    fn memories(&self) -> usize {
        1
    }

    fn tables(&self) -> usize {
        MAX_TABLES
    }
}
