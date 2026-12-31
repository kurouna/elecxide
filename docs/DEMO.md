# 紹介デモの撮り方

本物の elecxide を、使う人に見えない画面で動かして撮り、字幕と打ったキーを付けて mp4 にする。画面を録るのではないので、撮っている間もほかの作業ができ、デスクトップもポインタも映らない。Windows だけで動く。

```powershell
cargo build --release -p app
cargo run -p app --example demo -- target/release/elecxide.exe C:/elecxide-demo target/demo
electron scripts/demo/encode.cjs target/demo target/demo/elecxide-demo.mp4
```

| 段 | 何をするか |
|:---|:---|
| `crates/app/examples/demo/project.rs` | 題材を作る。毎回作り直す。自分の付けた印の無いフォルダは消さない |
| `crates/app/examples/demo/scenes.rs` | 筋書き。elecxzy から変えたところを中心に見せる |
| `crates/app/examples/demo/film.rs` | 打鍵を届け、変わった所だけを `frames.bin` に、字幕とキーの時刻を `timeline.json` に書く |
| `scripts/demo/encode.*` | 重ねて描き、mp4 (H.264、1280x720) にする。撮ったのと同じ長さだけ掛かる |

動画にするところだけ [Electron](https://www.electronjs.org/) を使う (elecxzy と同じ仕掛け)。リポジトリには入れていないので、elecxzy の `node_modules/electron/dist/electron.exe` などを使う。

確かめるときは、場面を選んで短く撮り、時刻 (秒) を渡して絵を 1 枚に並べる。

```powershell
cargo run -p app --example demo -- target/release/elecxide.exe C:/elecxide-demo target/demo compare history
electron scripts/demo/encode.cjs target/demo target/demo/sheet.mp4 6,9,12,16
```

## 守ること

- **使う人の名前を映さない。** 題材のパスはモードラインに出る。名前を含む場所は、始める前に断る。設定も Mozc の学習も、一時フォルダに作り直したものを使う。
- 次の打鍵に要ることは、時間でなく題で待つ (`until_title`)。裏で届く一覧だけは、届く長さを置く。
- 字幕は、読み終えるまで替わらない (`READING`)。全体は 100 秒ほどに収める。
- AI エージェントは、選ぶところまでを見せる。動かすと、使う人の契約で外につながる。
