# gpuixzy の開発ルール

Emacs の操作感を持つ、速くて省メモリなテキストエディタ (Rust + gpui)。元の仕様は `../elecxzy-dev`。読むだけで、書き換えない。

- 設計と理由: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。設計を変える前に読み、変えたら同じ commit で直す。
- elecxzy と変えた挙動と、まだ無いもの: [docs/DIFFERENCES.md](docs/DIFFERENCES.md)

## 進め方

- 試験を先に書く。elecxzy に同じ機能の試験があれば、項目をそこから採り、冒頭に `//! 元: …` と書く。
- その場しのぎをしない。今の骨組みに載らない機能が出たら、骨組みのほうを直す。
- 使うものが無いうちは作らない。
- elecxzy の仕様のせいで素直に作れないとき、または操作感が大きく変わるときは、案と理由を示して先に相談する。
- 次の 3 つがすべて通ってから commit する。

```bash
cargo fmt --check
cargo clippy --workspace --all-targets   # 警告も 0
cargo test --workspace
```

- commit の題は `type(scope): english summary / 日本語要約`、本文も英語と日本語。`Co-Authored-By` は付けない。

## ファイルとフォルダ

- **1 ファイルは 1,000 行まで。** 500 行を超えたら、役割で分けられないか見直す。
- **1 フォルダのソースは 15 個まで。** 超える前に、役割ごとのサブフォルダに分ける。`mod.rs` には、そのフォルダの役割を 1 行書く。
- ソースと試験を分ける。`src/` に `#[cfg(test)]` を置かず、`tests/it/` を `src/` と同じ分け方にする。
- 調整値と上限は `crates/constants` だけに書く。1 つのファイルの中だけで意味を持つ値は、そのファイルの `const` でよい。

## 依存

- 向きは `crates/testkit/tests/it/main.rs` の `MAY_USE` が決める。クレートを足すときは、ここにも足す。
- `gpui` は `ui-gpui` と `app`、`unsafe` と OS の分岐は `platform` だけ。
- ファイル・子プロセス・スレッド・時計に触るのは `host` と `platform`、`ui-gpui`、`app` だけ。`editor` は `Effect` で頼む。
- 機能の状態は、その機能のファイルだけが触る。ほかの機能を直接呼ばず、共通の口 (`Listing`、`PanelSpec`、`Picker`) を使う。
- Zed の `editor`、`rope`、`text`、`markdown`、`settings_ui` などは GPL-3.0。読み写さず、依存もしない。

## 速さとメモリ

- 1 回の打鍵と描画の仕事は、見えている量に比例させる。ファイルの大きさに比例させない。長く掛かる仕事は `Task` で裏に回す。
- 何もしていないときは何も動かさない。ポーリングせず、描き直しは変わったときだけ頼む。
- 全体の高さ (px) を持たない。スクロールの位置は、本文の位置と段の中のずれで持つ。

## 注意

- `mozc_emacs_helper.exe` は、必ず `--profile_dir` に専用のフォルダを渡して起動する。渡さないと、利用者の Emacs の学習と辞書を使ってしまう。
- UNC パス (`\\host\…`) を、利用者が開くと言う前に触らない。Windows が認証情報を送る。

上の「ファイルとフォルダ」と「依存」は、行数・個数・置き場所まで `crates/testkit` の試験が見張る。
