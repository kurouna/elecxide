//! 題材。毎回作り直す。画面にパスが映るので、使う人の名前を含まない所に置く。

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::reels::Reel;

/// この印があるフォルダだけを、消して作り直す。
const MARK: &str = ".git/elecxide-demo";
/// 大きなファイルの行の数。
const LINES: usize = 3_000_000;

/// `FONT` は、動画ごとの文字の大きさに、`AGENT` は、見本のエージェントに置き換える。
const SETTINGS: &str = r#"{
  "clipboardIntegration": false,
  "theme": "slate-dark",
  "fontSize": FONT,
  "japaneseInputMethod": "mozc",
  "enablePlugins": true,
  "agentServers": { "Demo": "python \"AGENT\"" },
  "agent": "Demo",
  "lineNumberMode": true
}
"#;

/// 使う人の名前が映らないか。
pub fn check(folder: &Path) -> io::Result<()> {
    let home = std::env::home_dir().unwrap_or_default();
    let user = home.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !user.is_empty() && folder.to_string_lossy().to_lowercase().contains(&user) {
        return Err(io::Error::other("題材のフォルダに、使う人の名前が入っている"));
    }
    Ok(())
}

/// 題材を作り、設定のフォルダを返す。
pub fn make(folder: &Path, reel: &Reel) -> io::Result<PathBuf> {
    if folder.exists() {
        if !folder.join(MARK).is_file() && fs::read_dir(folder)?.next().is_some() {
            return Err(io::Error::other(format!("{} は、このデモの作ったものではない", folder.display())));
        }
        fs::remove_dir_all(folder)?;
    }
    fs::create_dir_all(folder.join("src"))?;
    fs::create_dir_all(folder.join("logs"))?;
    git(folder, &["init", "-q", "-b", "main"])?;
    fs::write(folder.join(MARK), "")?;
    for (key, value) in
        [("user.name", "demo"), ("user.email", "demo@example.com"), ("core.autocrlf", "false")]
    {
        git(folder, &["config", key, value])?;
    }
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo/sample");
    for name in ["README.md", "index.html", "src/scale.rs", "src/night.rs"] {
        fs::copy(sample.join(name), folder.join(name))?;
    }
    fs::write(folder.join(".gitignore"), "/logs/\n")?;
    git(folder, &["add", "-A"])?;
    git(folder, &["commit", "-q", "-m", "feat: notes and scales"])?;
    // 記録した後の書き換え。比較の場面で見せる
    let path = folder.join("src/scale.rs");
    let source = fs::read_to_string(&path)?;
    fs::write(path, source.replace("440.0", "442.0").replace("/ 12.0", "/ TONES"))?;
    if reel.needs_log {
        fs::write(folder.join("logs/access.log"), log())?;
    }

    let config = std::env::temp_dir().join("elecxide-demo-config");
    if config.exists() {
        fs::remove_dir_all(&config)?;
    }
    fs::create_dir_all(&config)?;
    let agent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/demo/agent.py");
    let agent = agent.to_string_lossy().replace('\\', "/");
    let settings = SETTINGS.replace("FONT", &reel.font_size.to_string()).replace("AGENT", &agent);
    fs::write(config.join("config.json"), settings)?;
    fs::write(config.join("state.json"), reel.state)?;
    Ok(config)
}

fn git(folder: &Path, args: &[&str]) -> io::Result<()> {
    let done = Command::new("git").arg("-C").arg(folder).args(args).stdout(Stdio::null()).status()?;
    if done.success() { Ok(()) } else { Err(io::Error::other(format!("git {args:?}"))) }
}

/// 中身は作り物。番地は、文書のために空けてあるもの。
fn log() -> String {
    let mut log = String::with_capacity(LINES * 80);
    for n in 0..LINES {
        let (hour, minute, second) = (n / 125_000, n / 2084 % 60, n / 35 % 60);
        let (host, page, status) = (n * 7 % 254 + 1, n * 7919 % 4096, [200, 200, 304, 200, 404][n % 5]);
        _ = writeln!(
            log,
            "2026-12-01T{hour:02}:{minute:02}:{second:02} 192.0.2.{host} GET /notes/{page} {status}"
        );
    }
    log
}
