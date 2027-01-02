# 紹介デモの撮り方

本物の elecxide を、使う人に見えない画面で動かして撮り、字幕と打ったキーを付けて mp4 にする。画面を録るのではないので、撮っている間もほかの作業ができ、デスクトップもポインタも映らない。Windows だけで動く。

```powershell
cargo build --release -p app
cargo run --release -p app --example demo -- target/release/elecxide.exe C:/elecxide-demo target/demo
electron scripts/demo/encode.cjs target/demo target/demo/elecxide-demo.mp4
```

| 段 | 何をするか |
|:---|:---|
| `crates/app/examples/demo/project.rs` | 題材を作る。毎回作り直す。自分の付けた印の無いフォルダは消さない |
| `crates/app/examples/demo/reels/` | 筋書き。動画 1 本が 1 ファイルで、`REELS` に 1 行。`intro` は elecxzy から変えたところ、`cursor` はカーソルの演出 9 種、`star-cat` は星空の猫、`readme` と `readme-agent` は README に載せる絵 |
| `crates/app/examples/demo/film.rs` | 打鍵を届け、変わった所だけを `frames.bin` に、字幕とキーの時刻を `timeline.json` に書く |
| `scripts/demo/encode.*` | 重ねて描き、mp4 (H.264、1280x720、60 コマ/秒) にする。撮ったのと同じ長さだけ掛かる |

動画にするところだけ [Electron](https://www.electronjs.org/) を使う (elecxzy と同じ仕掛け)。リポジトリには入れていないので、elecxzy の `node_modules/electron/dist/electron.exe` などを使う。

書き出すフォルダの後に動画の名前を渡すと、その 1 本を撮る。渡さなければ `intro`。

```powershell
cargo run --release -p app --example demo -- target/release/elecxide.exe C:/Users/Public/elecxide-vfx target/demo/cursor cursor
electron scripts/demo/encode.cjs target/demo/cursor target/demo/elecxide-cursor-vfx.mp4
```

撮るほうも `--release` で作る。間に合わないとコマが落ちる。`star-cat` は、猫が眠るまで本当に 3 分待つ。

確かめるときは、場面を選んで短く撮り、時刻 (秒) を渡して絵を 1 枚に並べる。

```powershell
cargo run --release -p app --example demo -- target/release/elecxide.exe C:/elecxide-demo target/demo compare history
electron scripts/demo/encode.cjs target/demo target/demo/sheet.mp4 6,9,12,16
```

## README の絵

`docs/images` の絵は、`readme` と `readme-agent` の場面を撮って取り出す。大きさは 960x560 で、GitHub でもほぼそのままの大きさで読める。Electron は要らない。Python は要る。`japanese` の場面には Mozc も要るので、先に `python scripts/fetch-mozc.py` で置く。

```powershell
cargo run --release -p app --example demo -- target/release/elecxide.exe C:/Users/Public/tiny-synth target/demo/readme readme
python scripts/demo/stills.py target/demo/readme docs/images
cargo run --release -p app --example demo -- target/release/elecxide.exe C:/Users/Public/tiny-synth target/demo/readme readme-agent
python scripts/demo/stills.py target/demo/readme docs/images
```

`readme-agent` の話し相手は、決まった返事をする見本 (`scripts/demo/agent.py`)。外とはつながらない。

`docs/images/banner.svg` は、GitHub のソーシャルプレビュー (リンクを貼ったときに出る絵) のもと。`scripts/drawings.py` が作り、PNG にしたものをリポジトリの設定に入れてある。

## 守ること

- 画面の倍率は 100% にする。本文を押す所は画素で決めてあり、ほかの倍率では別の行に当たる。
- **使う人の名前を映さない。** 題材のパスはモードラインに出る。題材の親をホームとして動かすので、`~` から始まる。名前を含む場所は、始める前に断る。設定も Mozc の学習も、一時フォルダに作り直したものを使う。
- 次の打鍵に要ることは、時間でなく題で待つ (`until_title`)。裏で届く一覧だけは、届く長さを置く。
- 字幕は、読み終えるまで替わらない (`READING`)。全体は 100 秒ほどに収める。
- 本物の AI エージェントは、選ぶところまでを見せる。動かすと、使う人の契約で外につながる。話すところは、見本 (`scripts/demo/agent.py`) で見せる。
