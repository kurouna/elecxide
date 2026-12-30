//! 動かす仕組みの形。

use std::fmt::Debug;
use std::sync::Arc;

use crate::{Brake, Input, Manifest, Output};

/// プラグインのファイルを、動かせるものにする仕組み。
pub trait Runtime: Send + Sync {
    /// この拡張子のファイルを読むか。
    fn reads(&self, extension: &str) -> bool;

    /// 動かせる形にする。プラグインの中身は、まだ動かさない。わざと複雑に作ったファイルでは、いつまでも終わらないことがある。
    fn load(&self, file: &[u8]) -> Result<Arc<dyn Program>, String>;
}

/// 読み込んだプラグイン。呼ぶたびにまっさらな所で動き、前の呼び出しの跡は残らない。
///
/// どんなプラグインでも、返すか、`brake` を引けば終わること。落ちるものは `Err` にする。
pub trait Program: Debug + Send + Sync {
    /// 名乗らせる。
    fn describe(&self, brake: &Brake) -> Result<Manifest, String>;

    fn run(&self, input: &Input, brake: &Brake) -> Result<Output, String>;
}
