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

## コーディングエージェント

`C-c i` で、AI のコーディングエージェントと話すサイドバーが出る。初めてのフォルダでは、触らせてよいか尋ねる。

- 相手は `M-x agent-select` で選ぶ (Claude、Codex、Gemini、Copilot、OpenCode)。多くは `npx` で動くので、[Node.js](https://nodejs.org/) が要る。初めては取り寄せるので、起きるまでに少し待つ。
- [Agent Client Protocol](https://agentclientprotocol.com/) を話すものなら、`M-x agent-servers` に `{"名前": "起動する行"}` と書けば足せる。
- `Enter` で送り、`S-Enter` で改行。`C-c C-c` で止める。許可の問いには `C-c C-a` (許す) か `C-c C-r` (断る)、または会話のボタンで答える。キーは今回だけの答えで、見えている問いにだけ効く。
- `C-c I` で、選んだ所かファイルの名前を依頼に足す。`C-c C-o` で、モデルやモードを選ぶ。
