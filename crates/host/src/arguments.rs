//! 起動するときの引数。

use std::ffi::OsString;
use std::path::PathBuf;

/// 設定を置くフォルダを変える。別の設定で試すとき用。
const CONFIG_DIR: &str = "--config-dir";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    /// 設定を置くフォルダ。言われなければ `None`。
    pub config: Option<PathBuf>,
    /// 開くファイル。
    pub files: Vec<PathBuf>,
}

impl Arguments {
    /// 分からなければ断る。取り違えて、いつもの設定に書き込まない。
    pub fn read(given: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let (mut read, mut given) = (Self::default(), given.into_iter());
        while let Some(argument) = given.next() {
            if argument == CONFIG_DIR {
                let dir = given.next().filter(|dir| !dir.is_empty());
                read.config = Some(dir.ok_or_else(|| format!("{CONFIG_DIR} needs a folder"))?.into());
            } else {
                read.files.push(argument.into());
            }
        }
        Ok(read)
    }
}
