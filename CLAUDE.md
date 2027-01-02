# elecxide の開発ルール

Emacs の操作感を持つ、速くて省メモリなテキストエディタ (Rust + gpui)。元の仕様は `../elecxzy-dev`。読むだけで、書き換えない。

- 設計と理由: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。設計を変える前に読み、変えたら同じ commit で直す。
- elecxzy と変えた挙動と、まだ無いもの: [docs/DIFFERENCES.md](docs/DIFFERENCES.md)

## 進め方

- 試験を先に書く。elecxzy に同じ機能の試験があれば、項目をそこから採り、冒頭に `//! 元: …` と書く。
- 期待する値は、仕様 (elecxzy の試験、Emacs の決まり、`docs/DIFFERENCES.md`) から書く。今の動きを写すと、誤りが正解になる。
- 試験の漏れや誤りを見つけたら、同じ種類がほかにも無いかを必ず探し、表や proptest でまとめて守る。
- その場しのぎをしない。今の骨組みに載らない機能が出たら、骨組みのほうを直す。
- **不具合を直すときは、設計を振り返る。** 再現する試験を書いた後、次の 3 つを確かめ、設計に原因があれば設計から直す。
  1. なぜこの不具合を書けてしまったか (状態が 2 か所にある、確かめる時と行う時がずれている、失敗を捨てられる、など)。
  2. 同じ原因の不具合が、ほかの所に無いか。
  3. 型、入口の数、試験で、二度と書けないようにできないか。
- 使うものが無いうちは作らない。
- elecxzy の仕様のせいで素直に作れないとき、または操作感が大きく変わるときは、案と理由を示して先に相談する。
- commit する前に、次を通す。全試験 (`cargo test --workspace`) は、タグを付けてリリースするときと、利用者に指示されたときに走らせる。

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings   # 警告も 0
cargo test -p <クレート> --test it -- <モジュール>        # 変えた所と、それを使う所
cargo build --release
```

- クレート、依存、ファイルの置き場所を変えたら、`cargo test -p testkit` も走らせる。文書だけの変更なら、どれも要らない。
- commit の題は `type(scope): english summary / 日本語要約`、本文も英語と日本語。`Co-Authored-By` は付けない。

## ファイルとフォルダ

- **1 ファイルは 1,000 行まで。** 500 行を超えたら、役割で分けられないか見直す。
- **1 フォルダのソースは 15 個まで。** 超える前に、役割ごとのサブフォルダに分ける。`mod.rs` には、そのフォルダの役割を 1 行書く。
- ソースと試験を分ける。`src/` に `#[cfg(test)]` を置かず、`tests/it/` を `src/` と同じ分け方にする。
- 調整値と上限は `crates/constants` だけに書く。1 つのファイルの中だけで意味を持つ値は、そのファイルの `const` でよい。

## 依存

- 向きは `crates/testkit/tests/it/main.rs` の `MAY_USE` が決める。クレートを足すときは、ここにも足す。
- `gpui` は `ui-gpui` と `app`、OS の分岐は `platform` だけ。`unsafe` は `platform` と、C の文法を呼ぶ `grammars` だけ。
- `wasmtime` は `wasm` だけ。`wasm` を使うのは `host/src/plugins`、`plamo` を使うのは `host/src/translation` だけ。ほかからは `plugin` と `translate` の口を通す。
- ファイル・子プロセス・スレッド・時計に触るのは `host` と `platform`、`ui-gpui`、`app` だけ。`editor` は `Effect` で頼む。
- 機能の状態は、その機能のファイルだけが触る。ほかの機能を直接呼ばず、共通の口 (`Listing`、`PanelSpec`、`Picker`、`Thing`) を使う。
- **何について頼まれたかを持ち運ぶ。** 問いの答えや裏の返事が届いた時に「今の行」「今の保管庫」を読み直さない。`subject`、行の `Thing`、返事の番号を使う。
- Zed の `editor`、`rope`、`text`、`markdown`、`settings_ui` などは GPL-3.0。読み写さず、依存もしない。

## 速さとメモリ

- 1 回の打鍵と描画の仕事は、見えている量に比例させる。ファイルの大きさに比例させない。長く掛かる仕事は `Task` で裏に回す。
- 毎回走る処理は、元の版が変わっていなければ何もしない。
- 何もしていないときは何も動かさない。ポーリングせず、描き直しは変わったときだけ頼む。
- 全体の高さ (px) を持たない。スクロールの位置は、本文の位置と段の中のずれで持つ。

## 注意

- `mozc_emacs_helper.exe` は、必ず `--profile_dir` に専用のフォルダを渡して起動する。渡さないと、利用者の Emacs の学習と辞書を使ってしまう。
- 裏のスレッドは、持ち主を手放せば終わるようにする。自分への送り口を持つスレッドには、終わりを送る。
- OS に預けるのは値だけ。ポインタを預けると、いつ使われるかをこちらで決められない。
- UNC パス (`\\host\…`) を、利用者が開くと言う前に触らない。Windows が認証情報を送る。設定やリンクがそこを指していることもある。
  作業ツリーや設定に書いてある先を host から見るときは、`host::local` を通す。
  ひとりでに読む所を足したら、`editor/tests/it/outside/network.rs` にも足す。

## 環境ごとの確認と配布

- `crates/platform` など OS で分かれる所を変えたら、`bash scripts/check-other-systems.sh` で Linux と macOS 向けの型を確かめる。初めに一度 `rustup target add x86_64-unknown-linux-gnu aarch64-apple-darwin`。
- 依存を変えたら、`UPDATE_LICENSES=1 cargo test -p testkit licenses` で `LICENSES-THIRD-PARTY.txt` を作り直す。
- 入れて配る Mozc はリポジトリに置かず、版と SHA-256 を `mozc-manifest.json` に書く。`python scripts/fetch-mozc.py` が `vendor/mozc` に取ってくる (Windows の `package.py` は自分で呼ぶ)。
  版を上げるときは、`mozc-manifest.json` を書き換え (elecxzy のものと同じ形)、取ってきてから `cargo test -p host input_method` を通す。取ってくる台本を変えたら `python scripts/tests/fetch_mozc.py`。
- Mozc の結合試験は、取ってきた helper を使い捨てのフォルダで動かす (`ELECXIDE_MOZC_HELPER` で替えられる)。無ければ飛ばすので、全試験のときは `ELECXIDE_REQUIRE_MOZC=1` を付け、飛ばさず落ちるようにする。
  本物の翻訳エンジンの試験は、`ELECXIDE_ELECDEX` に用意の済んだ elecdex のフォルダを入れたときだけ動く。
- `README.md` のインストール、主な機能、数字、制限、キーを変えたら、同じコミットで `README.en.md` (要約) も直す。
- 配布物は `python scripts/package.py` が `target/dist` に作る。作れるのは動かした OS のものだけで、Windows のインストーラーには NSIS が要る。インストーラーは `python scripts/windows/check-installer.py` で確かめる。
- CI は `v*` のタグで走る。3 つの OS で全試験が通ると、配布物を下書きのリリースに付ける。タグは、利用者が言うまで付けない。
- `target` は、Windows 用を残し、Linux と macOS 用は確かめ終わったら消す。`cargo clean` は使わない。

上の「ファイルとフォルダ」と「依存」は、行数・個数・置き場所まで `crates/testkit` の試験が見張る。
