//! llama-server の起こし方。

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

/// 起こすもの。
#[derive(Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(&'static str, String)>,
}

impl fmt::Debug for Launch {
    /// 鍵の入る `env` は、名前だけを見せる。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<_> = self.env.iter().map(|(name, _)| name).collect();
        f.debug_struct("Launch")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("env", &names)
            .finish()
    }
}

impl Launch {
    /// この PC の中からだけ、`key` を知っているものだけが使えるサーバー。
    ///
    /// `key` は環境変数で渡す。引数は、ほかのプロセスからも読める。
    pub(crate) fn new(
        program: &Path,
        is_cpu_only: bool,
        (model, context): (&Path, u32),
        port: u16,
        key: &str,
    ) -> Self {
        let (context, port) = (context.to_string(), port.to_string());
        let mut args: Vec<OsString> = vec!["-m".into(), model.into()];
        let rest = [
            "-c",
            &context,
            "--host",
            "127.0.0.1",
            "--port",
            &port,
            "--alias",
            "plamo-3-translate",
            "--no-webui",
            "-np",
            "1",
            "--log-colors",
            "off",
        ];
        args.extend(rest.map(OsString::from));
        if is_cpu_only {
            args.extend(["-ngl", "0"].map(OsString::from));
        }
        // モデルのファイルを掴み続けない。elecdex が消したり入れ替えたりできなくなる。
        // 引数の名前はビルドで変わり、知らない引数では起動しない。知らない環境変数は無視される
        let env = vec![
            ("LLAMA_API_KEY", key.to_owned()),
            ("LLAMA_ARG_LOAD_MODE", "none".to_owned()),
            ("LLAMA_ARG_NO_MMAP", "1".to_owned()),
        ];
        Self { program: program.to_owned(), args, env }
    }
}

/// サーバーの設定を変えるか、鍵を渡す環境変数か。使う人の環境にあっても、起こすものには渡さない。
pub fn is_engine_variable(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["LLAMA_ARG_", "LLAMA_API_KEY"].iter().any(|start| name.starts_with(start))
}
