<p align="center">
  <img src="./docs/images/banner.svg" width="800" alt="elecxide - Next-generation Emacs-like native editor">
</p>

# elecxide

Emacs の操作感と UI/UX を再現する [elecxzy](https://github.com/kurouna/elecxzy) の設計思想を受け継ぎ、Rust と [GPUI](https://www.gpui.rs/) で一から書き直したネイティブテキストエディタです。  
名前の由来は `elec` + `xyzzy` の `x` + `oxide`（錆）です。

## 主な機能

- **Emacs 互換の操作体系**: 標準キーバインド、`M-x` コマンドパレット（説明・キー表示付き）、キーボードマクロ、レジスタ、矩形編集、インクリメンタル検索・正規表現置換
- **高速なネイティブ描画**: GPUI による GPU レンダリング、巨大ファイルのスムーズなスクロール、複数ペイン分割、タブ表示、左右ドック式のサイドバー
- **コード編集支援**: Tree-sitter によるシンタックスハイライト・アウトライン表示、括弧に基づく自動インデント、`.gitignore` 対応の `grep` / ファイル検索
- **プレビュー & 開発ツール**: Markdown / HTML ライブプレビュー（Mermaid 図・埋め込み画像対応）、印刷と PDF 出力（Edge か Chrome を使用）、独自の Myers ベース差分比較（ファイル・フォルダ）、Git 連携、電卓（Calc）、シェル実行
- **拡張性と日本語環境**: Mozc 連携、PLaMo による完全ローカル翻訳、サンドボックス化された WebAssembly プラグイン、ACP 対応の AI コーディングエージェント・サイドバー

## 対応プラットフォーム

| OS | 状態 |
|:---|:---|
| **Windows** | 実機 GUI 動作確認済み・CI テスト対象 |
| **macOS / Linux** | CI にてビルド・自動テスト・起動確認済み。配布物（dmg、deb、AppImage）は試験的なもの（人が使っての確認は Windows のみ。arm64 の Linux は起動だけを確認）。日本語入力は OS の IME を使用 |

> CI は `v0.1.0` 形式のバージョンタグをプッシュした際に実行されます。すべて通ると、Windows・macOS・Linux の配布物を下書きのリリースに付けます。

## クイックスタート

Rust ツールチェーンは `rust-toolchain.toml` に従い `rustup` によって自動的に導入されます。Linux では、先に `libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig-dev`（Debian / Ubuntu のパッケージ名）を入れます。

初回のビルドは、多くの言語の文法を組み立てるため時間がかかります。2 回目からは変えた所だけです。作業ツリーを分けるときや `target` を消した後は、[sccache](https://github.com/mozilla/sccache) を入れて `RUSTC_WRAPPER=sccache` を設定すると、前の結果を使い回せます。

```powershell
cargo run --release -p app -- <ファイルパス>
```

別の設定ディレクトリを使って起動する場合は `--config-dir` を指定します。

```powershell
cargo run --release -p app -- --config-dir <ディレクトリパス> <ファイルパス>
```

Linux では、できた実行ファイルにシンボル（関数名の表）が残ります。次のコマンドで取り除くと、動作を変えずに小さくできます。代わりに、異常終了したときの呼び出し履歴に関数名が出なくなります。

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

設定ディレクトリ内には以下のファイルが保存されます。

- `config.json`: エディタ設定（`C-c s` の設定サイドバーからも変更可能。`M-x show-config` で開く）
- `keybinds.json`: キーバインドの上書き設定（`M-x show-keybinds-config` で開く）
- `color-config.json`: テーマごとの配色カスタマイズ（`M-x show-color-config` で開く）
- `state.json`: 前回開いていたファイルやウィンドウ位置などのセッション状態（破損時は `state.damaged.json` へ退避して初期化）

## 日本語入力（IME / Mozc）

デフォルトでは OS 標準の IME を使用します。Windows では Mozc（[mozc-emacs-standalone](https://github.com/kurouna/mozc-emacs-standalone)）を同梱しており、`M-x set-japanese-input-method` で `mozc` を選択するとすぐに使えます（`cargo` の出力先を `target` から変えている場合は、パスの指定が必要です）。別の `mozc_emacs_helper` を使う場合は `M-x set-mozc-helper-path` でパスを指定します。

`C-\` でオン／オフを切り替え、応答しなくなった場合は `M-x mozc-restart` で再起動できます。  
学習データは設定ディレクトリ配下の `mozc` に保存されます（`mozcProfileDir` で変更可能）。Emacs の Mozc プロファイルとは分離されています。

Linux では、`emacs-mozc-bin` などの `mozc_emacs_helper` のパス（例: `/usr/bin/mozc_emacs_helper`）を指定すると使えるようにしています（実機では未確認）。

- `mozcProfileDir` を変更する場合は、フォルダ名を `mozc` にしてください。
- ユーザー辞書の変更は、`mozc_server` が起動し直すまで反映されません。
- X11 で OS の IME（IBus / Fcitx）を有効にしたまま使うと、両方が働きます。
- 検索で漢字に一致させる機能（`kisha` → 記者）は使えません。

macOS では、このような Mozc は使えません。OS の IME をお使いください。

macOS と Linux では、OS の IME の切り替えには OS 側のキーを使います（`C-\` で切り替わるのは Mozc だけです）。

## ローカル翻訳（Built with PLaMo）

テキストを外部へ送信せず、ローカル環境だけで翻訳を実行できます。

- `M-x translate-region` / `M-x translate-buffer`: 選択範囲またはバッファ全体を翻訳して別ペインに表示
- `M-x translate-region-replace` / `M-x translate-buffer-replace`: 翻訳結果で元のテキストを置換
- `C-u` を前置すると翻訳先言語を指定可能（日本語訳の場合は文体も選択可能）
- 日本語入力時は英語へ、それ以外は日本語へ自動判定（1 回あたり最大 20,000 文字）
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

- **エージェント選択**: `M-x agent-select` から Claude / Codex / Gemini / Copilot / OpenCode を選択できます。多くは `npx` 経由で起動するため [Node.js](https://nodejs.org/) が必要です（初回起動時はパッケージ取得に時間がかかります）。
- **カスタムサーバー**: [Agent Client Protocol (ACP)](https://agentclientprotocol.com/) に対応したサーバーであれば、`M-x set-agent-servers`（または `config.json` の `"agentServers"`）に `{"名前": "起動コマンド"}` の形式で追加できます。
- **主な操作**（`C-c I` のほかは、サイドバーの中で使うキー）:
  - `Enter`: 送信 / `S-Enter`: 改行 / `C-c C-c`: 実行中断
  - `C-c C-a` / `C-c C-r`: 表示中の権限確認に対して今回のみ許可・拒否（画面に見えている確認にのみ有効）
  - `C-c I`: 選択範囲または現在のファイルパスをプロンプトに追加
  - `C-c C-o`: モデルや動作モードの切り替え
- **作業フォルダ**: ワークスペースにフォルダがあれば、見ているファイルの入っているフォルダ（どれにも入っていなければ最初のフォルダ）で働きます。無ければ、見ているファイルの Git リポジトリのルート（リポジトリの外なら、そのファイルのフォルダ）です。会話の先頭に `Works in …` と表示します。`C-u C-c C-n` で別のフォルダを選んで始められます。
- **過去の会話の続き**: `C-c C-l` で、このフォルダの過去の会話を選んで続けます（`C-u` を付けるとフォルダを選べます。リポジトリのルートで始めた会話は、ルートを選ぶと並びます）。端末の `claude` などで始めた会話も並びますが、端末で開いたままのものは、先に端末側を閉じてください。
- **複数の会話**: 仕事中に `C-c C-n` で新しい会話を始めると、前の会話は裏で仕事を続けます。`C-c C-b` で会話を切り替え、`M-x agent-close-conversation` で閉じます。同時に動くのは 4 つまでで、足りなくなると、手の空いた会話を休ませます（依頼を送れば続きから再開します）。同じフォルダで複数の会話を動かすと、互いの変更を上書きすることがあります。
- **`@` と `/`**: 依頼の行の先頭か空白の後で `@` を打つとファイルの名前を、先頭で `/` を打つとエージェントのコマンドを選べます（日本語入力中は `C-c @` と `C-c /`）。
- **変更の見直し**: 応答が終わると、エージェントがツールで変更したファイルを会話に表示します。クリックすると最後のコミットとの左右比較が開き、`diff-next-file` で次のファイルへ進めます（エージェントに頼む前からあった自分の変更も含みます。コマンドで変更されたファイルは `See all changes in Git` から確認してください）。
- **隠している間の知らせ**: 確認待ち・完了・エラーをモードラインに `[Claude asks]` のように表示し、クリックで会話を開きます。Windows では、別のアプリを使っている間はタスクバーで知らせます（`agentNotifications` を `false` にすると止まります）。

## ドキュメント

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — クレート構成とアーキテクチャ設計
- [docs/DIFFERENCES.md](docs/DIFFERENCES.md) — elecxzy との仕様差・未実装機能
- [docs/PLUGINS.md](docs/PLUGINS.md) — WebAssembly プラグイン開発ガイド
- [docs/REVIEWS.md](docs/REVIEWS.md) — コードレビュー・改善履歴
- [CLAUDE.md](CLAUDE.md) — 開発規約・制約事項

## 開発・テスト

コミット前に以下のチェックを実行します。

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

OS 依存コード（`crates/platform`）を変更した場合は、Windows 上から Linux / macOS 向けの型チェックも行います（初回のみ `rustup target add` で 2 ターゲットを追加）。

```powershell
bash scripts/check-other-systems.sh
```

同梱の Mozc を使った結合テストは、学習データ保護のため一時プロファイルで実行されます（`ELECXIDE_MOZC_HELPER` で別の helper を指定可能）。elecdex を使った結合テストは、以下の環境変数を設定した場合にのみ実行されます。

- `ELECXIDE_ELECDEX`: セットアップ済みの elecdex ディレクトリパス

配布物は `target/dist` に作ります。作れるのは、実行した OS のものだけです（Windows は zip とインストーラー、macOS は dmg、Linux は deb と AppImage）。Windows のインストーラーの作成には [NSIS](https://nsis.sourceforge.io/) が必要です。

```powershell
python scripts/package.py
```

Windows のインストーラーは、次のコマンドで確かめます。

```powershell
python scripts/windows/check-installer.py
```

紹介デモの撮り方は [docs/DEMO.md](docs/DEMO.md) を参照してください。

## ライセンス

[MIT License](LICENSE) — Copyright (c) 2026-2027 elecxzy project

組み込みライブラリ、同梱フォント（JetBrains Mono）、テーマ配色の権利表記は [LICENSES-THIRD-PARTY.txt](LICENSES-THIRD-PARTY.txt) にまとめています。  
**バイナリを配布する際は、`LICENSE` と `LICENSES-THIRD-PARTY.txt` を必ず同梱してください**（GPUI などの Apache-2.0 / BSD / MPL / Unicode ライセンス要件による）。  
Windows 版では、権利表記を含む `vendor/mozc` フォルダも `mozc` という名前で実行ファイルの隣に置いてください。

This software is based in part on the work of the Independent JPEG Group.

依存関係を変更した場合、ライセンス表記の差分はテストで検出されます。以下のコマンドで `LICENSES-THIRD-PARTY.txt` を再生成できます。

```powershell
$env:UPDATE_LICENSES = 1; cargo test -p testkit licenses; Remove-Item Env:UPDATE_LICENSES
```

## 謝辞

本アプリケーションは、以下の先駆的なエディタの設計と哲学に深くインスパイアされています。これらのソフトウェアを生み出した開発者とコミュニティの皆様に、最大限の敬意と謝意を表します。

- **GNU Emacs**
  - Copyright (C) 1985-2024 Free Software Foundation, Inc.
  - Created by Richard Stallman

- **xyzzy**
  - Copyright (c) 1996-2005 Tetsuya Kamei
  - Copyright (c) 2012-2014 xyzzy Project
