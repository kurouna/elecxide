# elecxide

[English](README.en.md)

[![最新リリース](https://img.shields.io/github/v/release/kurouna/elecxide?label=release)](https://github.com/kurouna/elecxide/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Platform: Windows / macOS / Linux](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)

**Emacs のキー操作で使いたい人のための、軽くて速いネイティブテキストエディタ**です。  
Windows で動作します（macOS と Linux は試験的）。**[最新版をダウンロード](https://github.com/kurouna/elecxide/releases/latest)** — オープンソース（MIT）、開発中です。  
[elecxzy](https://github.com/kurouna/elecxzy) の設計思想を受け継ぎ、Rust と [GPUI](https://www.gpui.rs/) で一から書き直しました。名前の由来は `elec` + `xyzzy` の `x` + `oxide`（錆）です。

> **English** — elecxide is a small, fast native text editor for people who want Emacs keybindings.
> It is written from scratch in Rust with GPUI, and comes with syntax highlighting, Git, Markdown / HTML previews,
> Japanese input and a sidebar for AI coding agents. It runs on Windows; macOS and Linux builds are experimental.
> It does not run Emacs Lisp. **[Read more in English](README.en.md)** · **[Download](https://github.com/kurouna/elecxide/releases/latest)**

**起動 約 276 ms、起動後のメモリ 約 73 MB** — Electron 製の elecxzy と比べて、起動は約 3.9 倍速く、メモリは約 4 分の 1 です（v0.2.0、[条件と比較](#パフォーマンス参考値)）。

**Emacs そのものではありません**

- Emacs Lisp は動きません。設定は JSON、拡張は WebAssembly プラグインで行います。
- macOS 版と Linux 版は、自動テストと起動確認のみを行った試験的なものです。
- コマンド名と標準キーは elecxzy に合わせています。elecxzy との違いや未実装の機能は [docs/DIFFERENCES.md](docs/DIFFERENCES.md) にまとめています。

![起動した時の画面。よく使うキーとコマンドの案内が並ぶ](docs/images/welcome.png)

ウィンドウは Emacs と同じキーで、好きなだけ分割できます（`C-x 2` / `C-x 3`）。

![3 つに分割したウィンドウ。HTML、Rust、Markdown を並べ、ミニバッファで電卓を使っている](docs/images/windows.png)

`M-x` の補完には、コマンドの説明と割り当てキーが並びます。

![M-x で buffer を検索し、コマンドの説明とキーが並んでいるところ](docs/images/commands.png)

## 主な機能

- **Emacs 風の操作**: 標準キーバインド、`M-x`、キーボードマクロ、レジスタ、矩形編集、インクリメンタル検索、正規表現置換
- **ネイティブ描画**: GPUI による GPU 描画。巨大ファイルのスクロール、ウィンドウ分割、タブ、左右のサイドバー
- **コード編集**: tree-sitter による色分けとアウトライン、自動インデント、`.gitignore` に従う `grep` とファイル検索
- **プレビューと開発ツール**: Markdown / HTML / Mermaid のプレビュー、印刷と PDF 出力（Edge か Chrome を使用）、差分比較、Git、電卓、シェル
- **日本語と拡張**: Mozc（Windows 版に同梱）、PLaMo によるローカル翻訳、WebAssembly プラグイン、AI コーディングエージェント

## パフォーマンス（参考値）

| 指標 | elecxide 0.2.0 | elecxzy 1.3.1 | VS Code 1.151.1 | Zed 1.33.0 | Emacs 31.1 |
|:---|---:|---:|---:|---:|---:|
| 起動して本文が出るまで | **276 ms** | 1068 ms | 2048 ms | 575 ms | 400 ms |
| 50 MB のファイルを開く | **297 ms** | 1173 ms | 2207 ms | 662 ms | 517 ms |
| 打鍵から画面まで | 17.4 ms | 31.7 ms | 15.6 ms | 31.1 ms | **14.1 ms** |
| 1 MB の貼り付け | **16.3 ms** | 51.3 ms | 82.1 ms | 33.9 ms | 57.7 ms |
| 起動後のメモリ | 73 MB | 300 MB | 1433 MB | 126 MB | **29 MB** |
| 待機中の CPU（1 コア = 100%） | 1.68% | 0.92% | 5.54% | 3.86% | **0.05%** |

太字は各行で最も良い値です。**ベンチマーク結果は、ノート PC 1 台で測定した参考値です。** エディタごとに備える機能が異なり、測定のたびに多少のばらつきもあります。

- **機種と版**: Core i5-1335U、メモリ 16 GB、Windows 11 Pro、AC 電源。測定は v0.2.0 時点（2027-01-01）のものです。v0.3.0 では再測定していません。
- **測り方**: どのエディタも新しい使い捨ての設定で起動し、操作してから画面が変わるまでの時間を外部から測定しています。起動は 5 回、50 MB のファイルは 3 回、打鍵は 100 回、貼り付けは 10 回の中央値です。メモリと CPU は全プロセスの合計で、1 回だけ測定した値です。
- **分解能**: 時間の測定精度は 1 フレーム（約 16.7 ms）です。打鍵での elecxide、VS Code、Emacs の差は、これを下回ります。

全項目の結果は [RESULTS.md](https://github.com/kurouna/elecxzy/blob/main/benchmark/compare/RESULTS.md)、測定手順と、公平に比べるための条件は[ベンチマークの説明](https://github.com/kurouna/elecxzy/blob/main/benchmark/compare/README.md)にあります。測定時の投稿は [X](https://x.com/elecxzy/status/2139029040237527523) にあります。

## インストール

**[最新リリースをダウンロード](https://github.com/kurouna/elecxide/releases/latest)** — お使いの OS に合うものを選んでください。

| OS | 配布物 | 状態 |
|:---|:---|:---|
| **Windows** | インストーラー（管理者権限は不要）、zip | 実機で動作確認済み |
| **macOS** | dmg（Apple シリコン用、Intel 用） | 試験的。自動テストと起動の確認のみ |
| **Linux** | deb、AppImage（x64、arm64） | 試験的。x64 は自動テストと起動、arm64 は起動の確認のみ |

- dmg、deb、AppImage は、v0.3.0 の次のリリースから提供します。v0.3.0 では、macOS 用は zip、Linux 用は tar.gz（x64 のみ）です。
- コード署名をしていないため、初回の起動時に OS の確認や許可が必要になることがあります。

## 画面

ファイルツリーとアウトラインを固定表示して、コードを編集している画面です。

![左にファイルツリー、中央に Rust のソース、右にアウトライン](docs/images/overview.png)

Markdown は、Mermaid の図も含めてエディタの中でプレビューできます（`C-c v`）。

![Markdown のプレビュー。見出し、Mermaid の図、表が並ぶ](docs/images/preview.png)

Git の変更は左右に並べて確認でき、右側はそのまま編集できます（`C-c g` の一覧で `Enter`）。

![最後のコミットと今のファイルの左右比較](docs/images/compare.png)

## ソースからのビルド

Rust ツールチェーンは `rust-toolchain.toml` に従い `rustup` によって自動的に導入されます。Linux では、事前に `libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig-dev`（Debian / Ubuntu でのパッケージ名）をインストールしてください。

初回は多くの言語の文法をビルドするため、時間がかかります。2 回目以降は、変更した部分だけがビルドされます。[sccache](https://github.com/mozilla/sccache) をインストールして `RUSTC_WRAPPER=sccache` を設定すると、作業ツリーを分けたときや `target` を削除した後にも、以前のビルド結果を再利用できます。

```powershell
cargo run --release -p app -- <ファイルパス>
```

Windows で同梱の Mozc を使う場合は、先に次のコマンドを一度実行します。リポジトリには Mozc が入っていないため、[mozc-emacs-standalone のリリース](https://github.com/kurouna/mozc-emacs-standalone/releases)から決まった版をダウンロードし、SHA-256 を確かめてから `vendor/mozc` に置きます（Python 3.9 以降が必要です）。実行しなくてもビルドと起動はでき、OS の IME を使えます。

```powershell
python scripts/fetch-mozc.py
```

別の設定ディレクトリを使って起動する場合は `--config-dir` を指定します。

```powershell
cargo run --release -p app -- --config-dir <ディレクトリパス> <ファイルパス>
```

Linux では、ビルドした実行ファイルにシンボル（関数名の情報）が残ります。次のコマンドで取り除くと、動作を変えずにファイルを小さくできます。ただし、異常終了時の呼び出し履歴に関数名が表示されなくなります。

```bash
strip target/release/elecxide
```

## 基本的なキーバインド

キーバインドは Emacs に準拠しています。`M-x` で全コマンドを説明・割り当てキー付きで検索できます。  
デフォルトのキーマップ全体は [assets/keymaps/default.json](assets/keymaps/default.json) を参照してください。

| キー | 機能 |
|:---|:---|
| `M-x` | コマンド一覧の検索・実行 |
| `C-c s` | 設定サイドバーを開く |
| `C-c w` | ワークスペース / ファイルツリーを開く |
| `C-c i` | AI コーディングエージェントのサイドバーを開く |
| `C-\` | 日本語入力（IME / Mozc）の切り替え |

## 設定とデータの保存先

| OS | 保存先ディレクトリ |
|:---|:---|
| **Windows** | `%APPDATA%\elecxide` |
| **macOS** | `~/Library/Application Support/elecxide` |
| **Linux** | `$XDG_CONFIG_HOME/elecxide`（未設定時は `~/.config/elecxide`） |

![C-c s で開いた設定サイドバー。既定から変えた項目に印が付く](docs/images/settings.png)

設定ディレクトリ内には以下のファイルが保存されます。

- `config.json`: エディタ設定（`C-c s` の設定サイドバーからも変更可能。`M-x show-config` で開く）
- `keybinds.json`: キーバインドの上書き設定（`M-x show-keybinds-config` で開く）
- `color-config.json`: テーマごとの配色カスタマイズ（`M-x show-color-config` で開く）
- `state.json`: 前回開いていたファイルやウィンドウ位置などのセッション状態（破損時は `state.damaged.json` へ退避して初期化）

## 日本語入力（IME / Mozc）

デフォルトでは OS 標準の IME を使用します。Windows では Mozc（[mozc-emacs-standalone](https://github.com/kurouna/mozc-emacs-standalone)）を同梱しており、`M-x set-japanese-input-method` で `mozc` を選択するとすぐに使えます。ソースからビルドした場合は、[先に Mozc のダウンロード](#ソースからのビルド)が必要です（`cargo` の出力先を `target` から変えている場合は、パスの指定も必要です）。別の `mozc_emacs_helper` を使う場合は `M-x set-mozc-helper-path` でパスを指定します。

![Mozc で「きしゃのきしゃがきしゃできしゃする」を変換しているところ](docs/images/japanese.png)

`C-\` でオン／オフを切り替え、応答しなくなった場合は `M-x mozc-restart` で再起動できます。  
学習データは設定ディレクトリ配下の `mozc` に保存されます（`mozcProfileDir` で変更可能）。Emacs の Mozc プロファイルとは分離されています。

Linux では、`emacs-mozc-bin` などの `mozc_emacs_helper` のパス（例: `/usr/bin/mozc_emacs_helper`）を指定すると Mozc を使えます（実機では未確認）。

- `mozcProfileDir` を変更する場合は、フォルダ名を `mozc` にしてください。
- ユーザー辞書の変更は、`mozc_server` が再起動するまで反映されません。
- X11 で OS の IME（IBus / Fcitx）を有効にしたまま使うと、両方が同時に動作します。
- 検索で漢字に一致させる機能（`kisha` → 記者）は使えません。

macOS では Mozc を使えません。OS の IME をお使いください。

macOS と Linux では、OS の IME は OS 側のキーで切り替えてください（`C-\` で切り替わるのは Mozc だけです）。

## ローカル翻訳（Built with PLaMo）

テキストを外部へ送信せず、ローカル環境だけで翻訳を実行できます。

- `M-x translate-region` / `M-x translate-buffer`: 選択範囲またはバッファ全体を翻訳して別ペインに表示
- `M-x translate-region-replace` / `M-x translate-buffer-replace`: 翻訳結果で元のテキストを置換
- `C-u` を前置すると翻訳先言語を指定可能（日本語訳の場合は文体も選択可能）
- 原文が日本語なら英語へ、それ以外なら日本語へ自動で翻訳（1 回あたり最大 20,000 文字）
- `C-g` で中断、`M-x translate-stop-engine` で推論エンジンを終了してメモリを解放

### 事前準備とライセンス上の注意

- 兄弟アプリ [elecdex](https://github.com/kurouna/elecdex) の `TRANSLATE` 画面から `SETUP` を完了しておく必要があります。elecxide は elecdex が取得した推論エンジン（`llama-server` / llama.cpp, MIT）とモデルを利用し、本体には同梱しません。
- 翻訳モデル **PLaMo 3 Translate** は Preferred Networks 社の [PLaMo コミュニティライセンス](https://plamo.preferredai.jp/info/plamo-community-license-ja) の下で提供されています。翻訳結果を公開する際は PLaMo 3 Translate の出力であることを明記し、法律・医療・金融などの重要な判断において唯一の根拠としないでください。商用利用する場合は Preferred Networks 社への登録およびライセンス上の売上条件を満たす必要があります。

## WebAssembly プラグイン

WebAssembly（`.wasm` / `.wat`）で `M-x` コマンドを追加できます。

- セキュリティのためデフォルトでは無効です。`M-x enable-plugins` で有効化します。
- プラグインはサンドボックス内でテキスト変換のみを行い、ファイルシステムやネットワークには一切アクセスできません。
- 作成方法・ABI 仕様の詳細は [docs/PLUGINS.md](docs/PLUGINS.md) を参照してください。

## AI コーディングエージェント

`C-c i` で AI コーディングエージェント用のサイドバーを開きます。初めて使うフォルダでは、エージェントを起動する前に許可を確認します。

![左に Rust のソース、右にエージェントとの会話。1 行の変更が差分で示されている。画面は見本のエージェント](docs/images/agent.png)

- **エージェント選択**: `M-x agent-select` から Claude / Codex / Gemini / Copilot / OpenCode を選択できます。多くは `npx` 経由で起動するため [Node.js](https://nodejs.org/) が必要です（初回起動時はパッケージ取得に時間がかかります）。
- **カスタムサーバー**: [Agent Client Protocol (ACP)](https://agentclientprotocol.com/) に対応したサーバーであれば、`M-x set-agent-servers`（または `config.json` の `"agentServers"`）に `{"名前": "起動コマンド"}` の形式で追加できます。
- **主な操作**（`C-c I` のほかは、サイドバーの中で使うキー）:
  - `Enter`: 送信 / `S-Enter`: 改行 / `C-c C-c`: 実行中断
  - `C-c C-a` / `C-c C-r`: 表示中の権限確認に対して今回のみ許可・拒否（画面に見えている確認にのみ有効）
  - `C-c I`: 選択範囲または現在のファイルパスをプロンプトに追加
  - `C-c C-o`: モデルや動作モードの切り替え
- **作業フォルダ**: ワークスペースにフォルダがあれば、表示中のファイルを含むフォルダ（どれにも含まれなければ最初のフォルダ）で作業します。無ければ、表示中のファイルの Git リポジトリのルート（リポジトリの外なら、そのファイルのフォルダ）を使います。作業フォルダは会話の先頭に `Works in …` と表示されます。別のフォルダで始めるには `C-u C-c C-n` を使います。
- **過去の会話の続き**: `C-c C-l` で、このフォルダでの過去の会話を選んで再開できます（`C-u` を付けるとフォルダも選べます。リポジトリのルートで始めた会話は、ルートを選ぶと表示されます）。ターミナルの `claude` などで始めた会話も表示されます。ターミナルで開いたままの会話は、先にターミナル側を閉じてから再開してください。
- **複数の会話**: エージェントの作業中に `C-c C-n` で新しい会話を始めると、前の会話はバックグラウンドで作業を続けます。`C-c C-b` で会話を切り替え、`M-x agent-close-conversation` で閉じます。同時に動かせる会話は 4 つまでです。上限に達すると、作業をしていない会話を一時停止します（依頼を送ると、続きから再開します）。同じフォルダで複数の会話を動かすと、互いの変更を上書きすることがあります。
- **`@` と `/`**: 依頼文の行頭か空白の後で `@` を入力するとファイル名を、先頭で `/` を入力するとエージェントのコマンドを選べます（日本語入力中は `C-c @` と `C-c /`）。
- **変更の見直し**: 応答が終わると、エージェントがツールで変更したファイルの一覧が会話に表示されます。クリックすると最後のコミットとの左右比較が開き、`diff-next-file` で次のファイルへ進めます。比較には、依頼する前に自分で加えた変更も含まれます。エージェントがコマンドで変更したファイルは、`See all changes in Git` から確認してください。
- **通知**: サイドバーを隠している間は、確認待ち・完了・エラーをモードラインに `[Claude asks]` のように表示します。クリックすると会話が開きます。Windows では、別のアプリを使っている間はタスクバーでも知らせます（`agentNotifications` を `false` にすると止まります）。

## ドキュメント

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — クレート構成とアーキテクチャ設計
- [docs/DIFFERENCES.md](docs/DIFFERENCES.md) — elecxzy との仕様差・未実装機能
- [docs/PLUGINS.md](docs/PLUGINS.md) — WebAssembly プラグイン開発ガイド
- [docs/REVIEWS.md](docs/REVIEWS.md) — コードレビュー・改善履歴
- [docs/DEMO.md](docs/DEMO.md) — 紹介デモの撮り方
- [CLAUDE.md](CLAUDE.md) — 開発の規約と、試験・配布物の作成手順

## ライセンス

[MIT License](LICENSE) — Copyright (c) 2026-2027 elecxzy project

組み込みライブラリ、同梱フォント（JetBrains Mono）、テーマ配色の権利表記は [LICENSES-THIRD-PARTY.txt](LICENSES-THIRD-PARTY.txt) にまとめています。  
**バイナリを配布する際は、`LICENSE` と `LICENSES-THIRD-PARTY.txt` を必ず同梱してください**（GPUI などの Apache-2.0 / BSD / MPL / Unicode ライセンス要件による）。  
Windows 版に Mozc を含める場合は、権利表記を含む `vendor/mozc` フォルダも `mozc` という名前で実行ファイルの隣に置いてください。

This software is based in part on the work of the Independent JPEG Group.

## 謝辞

本アプリケーションは、以下の先駆的なエディタの設計と哲学に深くインスパイアされています。これらのソフトウェアを生み出した開発者とコミュニティの皆様に、最大限の敬意と謝意を表します。

- **GNU Emacs**
  - Copyright (C) 1985-2024 Free Software Foundation, Inc.
  - Created by Richard Stallman

- **xyzzy**
  - Copyright (c) 1996-2005 Tetsuya Kamei
  - Copyright (c) 2012-2014 xyzzy Project
