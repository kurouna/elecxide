//! 本物の実行ファイルを、見えない画面で起こして確かめる (elecxzy の E2E に当たる)。
//!
//! ここで見るのは、ほかの試験では動かせない継ぎ目だけ。判断は `editor`、入出力は `host` の試験で確かめる。
//!
//! | 継ぎ目 | 試験 |
//! |:---|:---|
//! | 起動 → ウィンドウ → OS の打鍵 → 編集器 → ディスク → 終了 | `boot` |
//! | 閉じるボタンと未保存の問い、設定・割り当て・前回の続き、大きさ、シャットダウン | `boot` |
//! | 同梱の Mozc のプロセスと、本物の打鍵での変換、落ちた後の起こし直し、漢字の検索 | `japanese` |
//! | 外での書き換えの見張り、外のプログラム、ファイルを選ぶ OS の画面 | `outside` |
//! | 押した所の文字とタブ | `pointing` |
//! | 描いたもの、大きさの変更、ポインタの下の行、何もしないときの CPU | `drawing` |
//!
//! 見えない画面でも、OS の IME、書体の見え方、マウスの細かい動きは確かめられない。それは人が見る。

mod boot;
mod drawing;
mod japanese;
mod outside;
mod pointing;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use platform::stage::{Actor, Stage};

/// 混んだ PC でも届く長さ。ふつうは 1 秒も待たない。
const LIMIT: Duration = Duration::from_secs(30);

/// 標準の配色 `classic` の、モードラインと地の色。
const MODE_LINE: u32 = 0x0002_84c7;
const GROUND: u32 = 0x00ff_ffff;
/// `M` を 20 個描くと、これより多くの点に色が付く。またたくカーソルでは届かない。
const LINE: usize = 400;

/// 起動した elecxide。設定も Mozc の学習も、捨てるフォルダに置く。
struct App {
    name: String,
    actor: Actor,
    // 後に書いたものほど後に消える。動いているものを止めてから、フォルダを消す
    _stage: Stage,
    dir: tempfile::TempDir,
}

/// GitHub の計算機には、本物の画面を描くものが無い。手元で走らせる。
fn is_skipped() -> bool {
    let is_ci = std::env::var_os("CI").is_some();
    if is_ci {
        eprintln!("skipped: no display here");
    }
    is_ci
}

/// `settings` は、いつもの設定に足すもの。`content` を入れた `a.txt` を開いて始める。
fn start(name: &str, settings: &str, content: &str) -> App {
    let dir = tempfile::tempdir().expect("dir");
    std::fs::write(dir.path().join("a.txt"), content).expect("file");
    // クリップボードは、使う人のものと同じ
    let settings = format!(r#"{{ "clipboardIntegration": false{settings} }}"#);
    std::fs::create_dir(dir.path().join("config")).expect("config");
    std::fs::write(dir.path().join("config/config.json"), settings).expect("settings");
    let mut app = start_in(name, dir, &["a.txt"]);
    app.until("ファイルが開く", |app| app.actor.title().starts_with("a.txt - "));
    app
}

fn start_in(name: &str, dir: tempfile::TempDir, files: &[&str]) -> App {
    let stage = Stage::new(name).expect("a hidden desktop");
    let config = dir.path().join("config");
    let files: Vec<PathBuf> = files.iter().map(|file| dir.path().join(file)).collect();
    let args = [Path::new("--config-dir"), &config].into_iter().chain(files.iter().map(|f| &**f));
    let program = Path::new(env!("CARGO_BIN_EXE_elecxide"));
    let actor = stage.start(program, &args.collect::<Vec<_>>(), LIMIT).expect("a window");
    App { name: name.to_owned(), actor, _stage: stage, dir }
}

impl App {
    fn until(&mut self, what: &str, mut is_so: impl FnMut(&mut Self) -> bool) {
        let begun = Instant::now();
        while !is_so(self) {
            if begun.elapsed() > LIMIT {
                let picture = self.keep_picture();
                panic!("{what}: 起きない。画面は {}", picture.display());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// 落ちたときに人が見られるよう、画面を画像のファイルに残す。
    fn keep_picture(&self) -> PathBuf {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}.bmp", self.name));
        let Ok(picture) = self.actor.picture() else { return PathBuf::from("(写せない)") };
        let (width, height) = (picture.width as u32, picture.height as u32);
        let body: Vec<u8> = picture.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
        // 高さが負なら、上の行から並ぶ
        let head = [54 + body.len() as u32, 0, 54, 40, width, height.wrapping_neg(), 1 | 32 << 16];
        let mut file = b"BM".to_vec();
        file.extend(head.iter().chain(&[0; 6]).flat_map(|n| n.to_le_bytes()));
        file.extend(body);
        std::fs::write(&path, file).expect("picture");
        path
    }

    fn keys(&mut self, keys: &str) -> &mut Self {
        self.actor.press(keys).expect(keys);
        self
    }

    fn type_text(&mut self, text: &str) -> &mut Self {
        self.actor.type_text(text).expect(text);
        self
    }

    fn run(&mut self, command: &str) -> &mut Self {
        self.keys("M-x").type_text(command).keys("Enter")
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    /// 文字やカーソルを描いた点の数。
    fn ink(&self) -> usize {
        let picture = self.actor.picture().expect("picture");
        picture.pixels.iter().filter(|color| **color != GROUND && **color != MODE_LINE).count()
    }

    /// 今の本文。保存して、ディスクから読む。何か変えた後に呼ぶ。
    ///
    /// 打ったものが届く前の画面は、保存し終えたときと見分けられない。変わった印が出るのを、先に待つ。
    fn saved(&mut self) -> String {
        self.until("本文が変わる", |app| app.actor.title().starts_with('●'));
        self.keys("C-x C-s");
        self.until("保存", |app| !app.actor.title().starts_with('●'));
        self.read("a.txt")
    }

    /// 終わり、起こしたものも残っていない。
    fn ends(mut self) -> tempfile::TempDir {
        self.until("終了", |app| app.actor.ended().is_some());
        assert_eq!(self.actor.ended(), Some(0));
        self.until("起こしたものの終わり", |app| app.actor.usage().expect("usage").0 == 0);
        self.dir
    }
}
