# gpuixzy

Emacs の UI/UX を再現する [elecxzy](../elecxzy-dev) の思想を受け継ぐ、Rust 製のテキストエディタ。「gpuixzy」は開発名。

```powershell
cargo run --release -p app -- <ファイル>
```

- 開発のルール: [CLAUDE.md](CLAUDE.md)
- 設計: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- elecxzy との違いと、まだ無いもの: [docs/DIFFERENCES.md](docs/DIFFERENCES.md)

## 開発

Rust は `rust-toolchain.toml` の版が自動で入る。コミットの前に次の 3 つを通す。

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Mozc を使うテストは、環境変数 `GPUIXZY_MOZC_HELPER` に `mozc_emacs_helper.exe` の場所を入れたときだけ動く。
学習データを汚さないよう、必ず一時フォルダを渡して起動する。

## 設定と状態

設定は `config.json`、キーは `keybinds.json`、配色の上書きは `color-config.json` に書く。編集器が覚えるもの (前に開いていたファイル、ウィンドウの場所など) は
`state.json` にある。傷んでいたら `state.damaged.json` に退けて始め直す。別のフォルダを使うには `--config-dir <フォルダ>` を付ける。

日本語入力が止まったら `M-x mozc-restart` で起動し直せる。

## 翻訳 (Built with PLaMo)

`M-x translate-region` と `translate-buffer` で訳文を隣に出し、`-replace` の付くものは元の文と入れ替える。文はこの PC の外へ出ない。
`C-u` を付けると、訳先と文体を選べる。`C-g` でやめ、`M-x translate-stop-engine` でエンジンのメモリを空ける。

- 兄弟アプリ [elecdex](https://github.com/kurouna/elecdex) の TRANSLATE で用意したエンジンとモデルを使う。gpuixzy には同梱しない。
- モデルの PLaMo 3 Translate は、Preferred Networks が [PLaMo コミュニティライセンス](https://plamo.preferredai.jp/info/plamo-community-license-ja) の下で提供している。
  訳文を公表するときは PLaMo 3 Translate の出力であることを示し、法律・医療・金融などの重要な判断で、訳文を唯一の根拠にしない。
  商業目的で使うには、Preferred Networks への登録と、ライセンスの売上の条件を満たすことが要る。

## プラグイン

WebAssembly のプラグインで、`M-x` のコマンドを増やせる。既定では無効で、`M-x enable-plugins` で有効にする。
プラグインにできるのは本文の計算だけで、ファイルにも通信にも触れられない。書き方は [docs/PLUGINS.md](docs/PLUGINS.md)。

## コーディングエージェント

`C-c i` で、AI のコーディングエージェントと話すサイドバーが出る。初めてのフォルダでは、触らせてよいか尋ねる。

- 相手は `M-x agent-select` で選ぶ (Claude、Codex、Gemini、Copilot、OpenCode)。多くは `npx` で動くので、[Node.js](https://nodejs.org/) が要る。初めては取り寄せるので、起きるまでに少し待つ。
- [Agent Client Protocol](https://agentclientprotocol.com/) を話すものなら、`M-x agent-servers` に `{"名前": "起動する行"}` と書けば足せる。
- `Enter` で送り、`S-Enter` で改行。`C-c C-c` で止める。許可の問いには `C-c C-a` (許す) か `C-c C-r` (断る)、または会話のボタンで答える。キーは今回だけの答えで、見えている問いにだけ効く。
- `C-c I` で、選んだ所かファイルの名前を依頼に足す。`C-c C-o` で、モデルやモードを選ぶ。
