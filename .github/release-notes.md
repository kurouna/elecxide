<!-- 公開する前に、この上に変わったことを英語と日本語で書く -->

---

| System | File | How to start |
|:---|:---|:---|
| **Windows** (x64) | `-windows-x64-setup.exe` | Installer for the current user, no administrator rights needed / インストーラー（管理者の権限は不要） |
| | `-windows-x64.zip` | Extract and run `elecxide.exe` / 展開して `elecxide.exe` を実行 |
| **macOS** 12 or later | `-macos-arm64.dmg` (Apple silicon), `-macos-x64.dmg` (Intel) | Open it and drag `elecxide.app` to Applications / 開いて `elecxide.app` を Applications に入れる |
| **Linux** (x64, arm64) | `-linux-x64.deb`, `-linux-arm64.deb` | `sudo apt install ./elecxide-….deb` (Debian, Ubuntu) |
| | `-linux-x64.AppImage`, `-linux-arm64.AppImage` | Make it executable (`chmod +x`) and run it / 実行できるようにして (`chmod +x`) 動かす |

Linux needs glibc 2.35 or later and an up-to-date Vulkan driver (Mesa 23.2 draws nothing without a GPU).
Linux では、glibc 2.35 以降と新しめの Vulkan ドライバーが必要です（GPU の無い計算機の Mesa 23.2 では、画面が黒いままです）。

The macOS and Linux versions are **experimental**: they are built, tested and started automatically, but have not been used by hand. The bundled Japanese input (Mozc) is for Windows only; the others use the input method of the system.
macOS 版と Linux 版は**試験的**なものです。自動でビルド・テスト・起動を確かめていますが、人が使っての確認はしていません。同梱の日本語入力（Mozc）は Windows だけで、ほかは OS の入力方式を使います。

Settings are kept in `%APPDATA%\elecxide` (Windows), `~/Library/Application Support/elecxide` (macOS) and `~/.config/elecxide` (Linux), also after uninstalling.
設定は上の場所にあり、アンインストールしても残ります。

> ⚠️ The files are not code-signed; you can compare them with `SHA256SUMS.txt`. **Windows**: if a SmartScreen warning appears, click "More info" -> "Run anyway". **macOS**: after the first attempt is blocked, allow it in System Settings -> Privacy & Security -> "Open Anyway".

> ⚠️ コード署名をしていません。ファイルは `SHA256SUMS.txt` と照らし合わせられます。**Windows**: SmartScreen の警告が出た場合は「詳細情報」→「実行」で進んでください。**macOS**: 初めに開こうとして止められた後、「システム設定」→「プライバシーとセキュリティ」→「このまま開く」で許可してください。
