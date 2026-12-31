# elecxide

Emacs の UI/UX を再現する [elecxzy](https://github.com/kurouna/elecxzy) の思想を受け継ぐ、Rust 製のテキストエディタ。名前は elec + xyzzy の x + oxide (錆) から。

```powershell
cargo run --release -p app -- <ファイル>
```

動かして確かめているのは Windows だけ。macOS と Linux は、型と警告だけを `bash scripts/check-other-systems.sh` で確かめている。CI で組み立てとテストを通す設定もある。

キーは Emacs と同じ。`M-x` を押すと、すべてのコマンドが説明と割り当てたキーつきで並ぶ。標準のキーの一覧は [assets/keymaps/default.json](assets/keymaps/default.json)。

- プラグインの書き方: [docs/PLUGINS.md](docs/PLUGINS.md)
- 開発のルール: [CLAUDE.md](CLAUDE.md)
- 設計: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。レビューの記録: [docs/REVIEWS.md](docs/REVIEWS.md)
- elecxzy との違いと、まだ無いもの: [docs/DIFFERENCES.md](docs/DIFFERENCES.md)

## 設定と状態

設定は `config.json`、キーは `keybinds.json`、配色の上書きは `color-config.json` に書く。編集器が覚えるもの (前に開いていたファイル、ウィンドウの場所など) は
`state.json` にある。傷んでいたら `state.damaged.json` に退けて始め直す。別のフォルダを使うには `--config-dir <フォルダ>` を付ける。

置き場所は、Windows では `%APPDATA%\elecxide`、macOS では `~/Library/Application Support/elecxide`、Linux では `$XDG_CONFIG_HOME/elecxide`
(無ければ `~/.config/elecxide`)。`C-c s` で、すべての設定を並べたサイドバーが出る。

## 日本語入力

標準では OS の IME を使う。Mozc を使うには、`M-x set-mozc-helper-path` に [`mozc_emacs_helper.exe`](https://github.com/kurouna/mozc-emacs-standalone) の場所を入れ、
`M-x set-japanese-input-method` で `mozc` を選ぶ。`C-\` で切り替え、止まったら `M-x mozc-restart` で起動し直せる。
学習は設定のフォルダの `mozc` に置く (`mozcProfileDir` で替えられる)。Emacs の Mozc の学習とは分かれている。

## 翻訳 (Built with PLaMo)

`M-x translate-region` と `translate-buffer` で訳文を隣に出し、`-replace` の付くものは元の文と入れ替える。文はこの PC の外へ出ない。
訳先は、日本語の文なら英語、ほかは日本語。1 度に 20,000 文字まで。
`C-u` を付けると、訳先を選べる。訳先が日本語なら、文体も選べる。`C-g` でやめ、`M-x translate-stop-engine` でエンジンのメモリを空ける。

- 兄弟アプリ [elecdex](https://github.com/kurouna/elecdex) の TRANSLATE で、先に SETUP を済ませておく。使うのは、elecdex がライセンスへの同意を得て
  取ってきたエンジン (`llama-server`、llama.cpp、MIT) とモデルで、elecxide には同梱しない。
- モデルの PLaMo 3 Translate は、Preferred Networks が [PLaMo コミュニティライセンス](https://plamo.preferredai.jp/info/plamo-community-license-ja) の下で提供している。
  訳文を公表するときは PLaMo 3 Translate の出力であることを示し、法律・医療・金融などの重要な判断で、訳文を唯一の根拠にしない。
  商業目的で使うには、Preferred Networks への登録と、ライセンスの売上の条件を満たすことが要る。

## プラグイン

WebAssembly のプラグインで、`M-x` のコマンドを増やせる。既定では無効で、`M-x enable-plugins` で有効にする。
プラグインにできるのは本文の計算だけで、ファイルにも通信にも触れられない。書き方は [docs/PLUGINS.md](docs/PLUGINS.md)。

## コーディングエージェント

`C-c i` で、AI のコーディングエージェントと話すサイドバーが出る。初めてのフォルダでは、触らせてよいか尋ねる。

- 相手は `M-x agent-select` で選ぶ (Claude、Codex、Gemini、Copilot、OpenCode)。多くは `npx` で動くので、[Node.js](https://nodejs.org/) が要る。初めては取り寄せるので、起きるまでに少し待つ。
- [Agent Client Protocol](https://agentclientprotocol.com/) を話すものなら、`M-x set-agent-servers` (または `config.json` の `"agentServers"`) に `{"名前": "起動する行"}` と書けば足せる。
- `Enter` で送り、`S-Enter` で改行。`C-c C-c` で止める。許可の問いには `C-c C-a` (許す) か `C-c C-r` (断る)、または会話のボタンで答える。キーは今回だけの答えで、見えている問いにだけ効く。
- `C-c I` で、選んだ所かファイルの名前を依頼に足す。`C-c C-o` で、モデルやモードを選ぶ。

## 開発

Rust は `rust-toolchain.toml` の版が自動で入る。コミットの前に次の 3 つを通す。

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

OS で違う所 (`crates/platform`) を変えたら、Linux と macOS 向けの型も確かめる。初めに一度だけ、`rustup target add` で 2 つのターゲットを入れる。

```powershell
bash scripts/check-other-systems.sh
```

Mozc を使うテストは、環境変数 `ELECXIDE_MOZC_HELPER` に `mozc_emacs_helper.exe` の場所を入れたときだけ動く。
学習データを汚さないよう、必ず一時フォルダを渡して起動する。
翻訳を本物のエンジンで試すテストは、`ELECXIDE_ELECDEX` に用意の済んだ elecdex のフォルダを入れたときだけ動く。

## ライセンス

[MIT License](LICENSE)。Copyright (c) 2026 elecxzy project

組み込まれるライブラリと、配色の元にしたパレットの権利の表記は [LICENSES-THIRD-PARTY.txt](LICENSES-THIRD-PARTY.txt) にまとめてある。
**実行ファイルを配るときは、`LICENSE` と `LICENSES-THIRD-PARTY.txt` を必ず一緒に入れる。** gpui などの Apache License 2.0 や、BSD、MPL、Unicode のライセンスが求めている。

This software is based in part on the work of the Independent JPEG Group.

依存を変えると、表記とのずれを試験が見つける。次で作り直す。

```powershell
$env:UPDATE_LICENSES = 1; cargo test -p testkit licenses; Remove-Item Env:UPDATE_LICENSES
```
