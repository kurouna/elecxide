//! 筋書き。elecxzy から変えたところを中心に見せる (`docs/DIFFERENCES.md`)。

use std::io;

use crate::film::Film;

type Scene = fn(&mut Film) -> io::Result<()>;

/// 名前を渡せば、その場面だけを撮る。
const SCENES: &[(&str, Scene)] = &[
    ("welcome", welcome),
    ("commands", commands),
    ("huge", huge),
    ("syntax", syntax),
    ("panels", panels),
    ("preview", preview),
    ("compare", compare),
    ("history", history),
    ("japanese", japanese),
    ("extend", extend),
    ("looks", looks),
];

pub fn play(f: &mut Film, wanted: &[String]) -> io::Result<()> {
    f.card(&[
        "elecxide",
        "The elecxzy editor, rebuilt from scratch in Rust",
        "Emacs ライクなエディタ elecxzy を、Rust でゼロから",
    ])?;
    f.wait(2800)?;
    f.card(&[])?;
    for (name, scene) in SCENES {
        if wanted.is_empty() || wanted.iter().any(|w| w == name) {
            scene(f)?;
        }
    }
    f.card(&["elecxide", "github.com/kurouna/elecxide", "Open source (MIT) — 開発中 / work in progress"])?;
    f.wait(3500)
}

/// ファイルを開き、1 つのペインだけにする。
fn open(f: &mut Film, name: &str) -> io::Result<()> {
    f.keys("C-x C-f")?;
    f.write(name)?;
    f.wait(200)?;
    f.keys("Enter")?;
    f.until_title(name.rsplit('/').next().unwrap_or(name))
}

fn welcome(f: &mut Film) -> io::Result<()> {
    f.say(
        "The welcome page shows your own keys, and runs them",
        "案内に載るのは、今のキー割り当て。その場で動く",
    )?;
    f.wait(2600)?;
    for _ in 0..4 {
        f.quietly("Tab")?;
        f.wait(220)?;
    }
    f.wait(700)
}

fn commands(f: &mut Film) -> io::Result<()> {
    f.say("M-x tells what each command does, and its key", "M-x の候補に、説明と割り当てたキーが並ぶ")?;
    f.keys("M-x")?;
    f.write("buffer")?;
    f.wait(900)?;
    for _ in 0..5 {
        f.quietly("ArrowDown")?;
        f.wait(170)?;
    }
    f.wait(900)?;
    f.keys("C-g")
}

fn huge(f: &mut Film) -> io::Result<()> {
    f.say(
        "3 million lines: open, jump to the end, and edit at once",
        "300 万行のログ。開いてすぐ末尾へ飛び、すぐ書ける",
    )?;
    open(f, "logs/access.log")?;
    f.wait(700)?;
    f.keys("M->")?;
    f.wait(900)?;
    f.write("# the end")?;
    f.wait(500)?;
    f.keys("C-/")?;
    // 語ごとに戻る。残すと、閉じるときに尋ねられる
    while f.title().starts_with('●') {
        f.quietly("C-/")?;
        f.wait(120)?;
    }
    f.wait(300)?;
    f.keys("M-<")?;
    f.wait(500)?;
    for _ in 0..8 {
        f.quietly("C-v")?;
        f.wait(60)?;
    }
    f.wait(500)?;
    // 閉じて、次に開くファイルを探す所を、題材のフォルダに戻す
    f.quietly("C-x k Enter")
}

fn syntax(f: &mut Film) -> io::Result<()> {
    f.say(
        "tree-sitter reads CSS and JavaScript inside HTML",
        "tree-sitter で、HTML の中の CSS と JavaScript まで色分け",
    )?;
    open(f, "index.html")?;
    f.wait(2200)?;
    open(f, "src/scale.rs")?;
    f.wait(400)?;
    f.keys("C-c o")?;
    f.say("The outline comes from the same tree", "アウトラインも、同じ構文の木から")?;
    f.wait(700)?;
    for _ in 0..4 {
        f.quietly("n")?;
        f.wait(300)?;
    }
    f.wait(500)
}

fn panels(f: &mut Film) -> io::Result<()> {
    f.say(
        "Sidebars are buffers: pin as many as you like",
        "サイドバーも普通のバッファ。何枚でも留めておける",
    )?;
    f.quietly("s")?;
    f.quietly("q")?;
    f.keys("C-c g")?;
    f.wait(700)?;
    f.keys("s")?;
    f.quietly("q")?;
    f.wait(900)?;
    f.say("…and the usual keys work inside, even search", "いつもの移動も検索も、その中で効く")?;
    f.keys("C-c g")?;
    f.wait(300)?;
    f.keys("C-s")?;
    f.write("scale")?;
    f.wait(1100)?;
    f.keys("Enter")?;
    f.wait(500)?;
    // しまって、次の場面の本文を広くする。閉じて、題材のフォルダに戻る
    f.quietly("s q C-c o s q")?;
    f.quietly("C-x k Enter")
}

/// 書き換えてあるファイルを、一覧から選んで比べる。
fn compare(f: &mut Film) -> io::Result<()> {
    f.keys("C-c g")?;
    // 一覧が届くのを待つ。届く前に探すと、見つからない
    f.wait(700)?;
    f.quietly("M-<")?;
    f.quietly("C-s")?;
    f.write("scale")?;
    f.quietly("Enter")?;
    f.say("Git changes side by side", "Git の変更を、左右に並べて比べる")?;
    f.keys("Enter")?;
    f.wait(1600)?;
    f.keys("n")?;
    f.wait(900)?;
    f.say(
        "The right side is the real file: edit it right there",
        "右側は本物のファイル。見つけたその場で直せる",
    )?;
    f.keys("Enter")?;
    f.quietly("C-e")?;
    f.write(" // concert A")?;
    f.wait(900)?;
    f.keys("C-c C-c")?;
    f.wait(700)?;
    f.say("Take back only the part you want", "戻したい所だけを、元に戻す")?;
    f.keys("p")?;
    f.wait(700)?;
    f.keys("a")?;
    f.wait(1300)?;
    f.quietly("q")?;
    f.wait(300)
}

fn preview(f: &mut Film) -> io::Result<()> {
    open(f, "README.md")?;
    f.wait(500)?;
    f.say(
        "Markdown preview, drawn natively, Mermaid included",
        "Markdown も Mermaid の図も、ブラウザなしで描く",
    )?;
    f.keys("C-c v")?;
    f.wait(3000)?;
    f.say(
        "Read it with the same keys: search, select, copy",
        "読むのも、いつものキーで。検索も選択もコピーも",
    )?;
    f.keys("C-s")?;
    f.write("note")?;
    f.wait(600)?;
    f.keys("C-s")?;
    f.wait(500)?;
    f.keys("C-s")?;
    f.wait(700)?;
    f.keys("Enter")?;
    f.keys("C-c v")?;
    f.wait(300)
}

fn history(f: &mut Film) -> io::Result<()> {
    open(f, "README.md")?;
    f.quietly("M->")?;
    f.say(
        "Undo is a list: go back to any moment, and forward again",
        "undo は一覧から。どの時点へも戻れ、先へも進める",
    )?;
    for word in ["mono", "stereo", "surround"] {
        f.write(word)?;
        f.quietly("Enter")?;
    }
    f.keys("C-c u")?;
    f.wait(700)?;
    for _ in 0..4 {
        f.quietly("n")?;
        f.wait(250)?;
    }
    f.keys("Enter")?;
    f.wait(1000)?;
    f.keys("C-c u")?;
    f.quietly("M-<")?;
    f.wait(400)?;
    f.keys("Enter")?;
    f.wait(1000)
}

fn japanese(f: &mut Film) -> io::Result<()> {
    f.keys("C-x b")?;
    f.write("*scratch*")?;
    f.quietly("Enter")?;
    f.say("Japanese input is built in, with Mozc", "日本語入力は Mozc を同梱。入れたその日から使える")?;
    f.keys("C-\\")?;
    f.write("toukyounotenkihaharedesu")?;
    f.wait(400)?;
    f.keys("Space")?;
    f.wait(1100)?;
    f.keys("Enter")?;
    f.wait(500)?;
    f.keys("C-\\")?;
    f.quietly("Enter")?;
    f.say("Find kanji by typing romaji", "ローマ字のまま、漢字を検索")?;
    f.quietly("M-<")?;
    f.keys("C-s")?;
    f.write("tenki")?;
    f.wait(1600)?;
    f.keys("Enter")
}

fn extend(f: &mut Film) -> io::Result<()> {
    f.say(
        "Plugins are WebAssembly: any language, sandboxed",
        "プラグインは WebAssembly。言語を選ばず、外には触れない",
    )?;
    f.quietly("M->")?;
    f.command("hello-world")?;
    f.wait(1300)?;
    f.say(
        "Work with Claude, Codex, Gemini and others in a sidebar",
        "Claude、Codex、Gemini などと、サイドバーで一緒に書ける",
    )?;
    f.keys("M-x")?;
    f.write("agent-select")?;
    f.quietly("Enter")?;
    f.wait(2200)?;
    f.keys("C-g")
}

fn looks(f: &mut Film) -> io::Result<()> {
    open(f, "index.html")?;
    f.say("16 themes, and the glow of an old CRT", "16 種の配色と、ブラウン管の見た目")?;
    f.command("set-theme")?;
    for _ in 0..11 {
        f.quietly("ArrowDown")?;
        f.wait(420)?;
    }
    f.write("terminal-green")?;
    f.keys("Enter")?;
    f.wait(1500)?;
    f.command_with("set-theme", "slate-dark")?;
    f.say("Elenyan, the kitten, runs after your cursor", "子猫のエレにゃんが、カーソルを追いかける")?;
    f.command("set-cursor-vfx-elenyan")?;
    for keys in ["C-n C-n C-n C-n", "C-e", "C-n C-n C-n C-n C-n C-n C-n C-n C-n C-n", "C-e"] {
        f.quietly(keys)?;
        f.wait(1400)?;
    }
    f.wait(900)
}
