# elecxide

[日本語](README.md)

[![Latest release](https://img.shields.io/github/v/release/kurouna/elecxide?label=release)](https://github.com/kurouna/elecxide/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Platform: Windows / macOS / Linux](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)

**A small, fast native text editor for people who want Emacs keybindings.**  
It runs on Windows; the macOS and Linux builds are experimental. **[Download the latest release](https://github.com/kurouna/elecxide/releases/latest)**. It is open source (MIT) and under active development.  
Written from scratch in Rust with [GPUI](https://www.gpui.rs/), in the spirit of [elecxzy](https://github.com/kurouna/elecxzy). The name is `elec` + the `x` of `xyzzy` + `oxide`.

> This page is a summary. For full details, see the [Japanese README](README.md), which takes precedence if the two differ. The documents in `docs/` are also in Japanese.

**Starts in about 276 ms and uses about 73 MB of memory after startup.** That is about 3.9 times as fast to start as the Electron-based elecxzy, with about a quarter of the memory (v0.2.0, [conditions and comparison](#performance-for-reference)).

**This is not Emacs itself**

- It does not run Emacs Lisp. Settings are written in JSON, and extensions are WebAssembly plugins.
- The macOS and Linux builds are experimental. They have only been through automated tests and a startup check.
- Command names and default keybindings follow elecxzy. See [docs/DIFFERENCES.md](docs/DIFFERENCES.md) (in Japanese) for the differences and missing features.

![The start page, listing the most commonly used keys and commands](docs/images/welcome.png)

Split windows as many times as you like, with the same keys as in Emacs (`C-x 2` / `C-x 3`).

![Three windows with HTML, Rust and Markdown, and the calculator in the minibuffer](docs/images/windows.png)

`M-x` completion shows what each command does and which key runs it.

![Searching for "buffer" in M-x: commands with their descriptions and keys](docs/images/commands.png)

## Features

- **Emacs-like editing**: standard keybindings, `M-x`, keyboard macros, registers, rectangles, incremental search, regexp replace
- **Native rendering**: GPU rendering with GPUI, scrolling through huge files, split windows, tabs, sidebars on either side
- **Code**: syntax highlighting and outlines with tree-sitter, automatic indentation, `grep` and file search that respect `.gitignore`
- **Previews and tools**: Markdown / HTML / Mermaid previews, printing and PDF export (using Edge or Chrome), diff, Git, calculator, shell
- **Japanese input and extensions**: Mozc (bundled with the Windows version), local translation with PLaMo, WebAssembly plugins, a sidebar for AI coding agents

## Performance (for reference)

| Metric | elecxide 0.2.0 | elecxzy 1.3.1 | VS Code 1.151.1 | Zed 1.33.0 | Emacs 31.1 |
|:---|---:|---:|---:|---:|---:|
| Startup until text appears | **276 ms** | 1068 ms | 2048 ms | 575 ms | 400 ms |
| Open a 50 MB file | **297 ms** | 1173 ms | 2207 ms | 662 ms | 517 ms |
| Keypress to screen | 17.4 ms | 31.7 ms | 15.6 ms | 31.1 ms | **14.1 ms** |
| Paste 1 MB | **16.3 ms** | 51.3 ms | 82.1 ms | 33.9 ms | 57.7 ms |
| Memory after startup | 73 MB | 300 MB | 1433 MB | 126 MB | **29 MB** |
| Idle CPU (one core = 100%) | 1.68% | 0.92% | 5.54% | 3.86% | **0.05%** |

Bold marks the best value in each row. **These are reference figures from a single laptop.** The editors differ in what they offer, and results vary somewhat from run to run.

- **Machine and version**: Core i5-1335U, 16 GB of memory, Windows 11 Pro, on AC power. Measured with v0.2.0 on 2027-01-01; v0.3.0 has not been measured.
- **Method**: each editor was started with a fresh, throwaway profile and timed externally, from the action to the change on the screen. Times are medians of 5 startups, 3 openings of the 50 MB file, 100 keypresses and 10 pastes. Memory and CPU are totals across all processes, measured once.
- **Resolution**: times are accurate to one frame (about 16.7 ms). The keypress differences between elecxide, VS Code and Emacs are smaller than that.

See [all results](https://github.com/kurouna/elecxzy/blob/main/benchmark/compare/RESULTS.md), [how they were measured](https://github.com/kurouna/elecxzy/blob/main/benchmark/compare/README.md) (both in Japanese), and [the post on X](https://x.com/elecxzy/status/2139029040237527523).

## Installation

**[Download the latest release](https://github.com/kurouna/elecxide/releases/latest)** and choose the file for your operating system.

| OS | Package | Status |
|:---|:---|:---|
| **Windows** | Installer (no administrator rights needed), zip | Tested on real hardware |
| **macOS** | dmg (Apple silicon, Intel) | Experimental: automated tests and a startup check only |
| **Linux** | deb, AppImage (x64, arm64) | Experimental: automated tests and a startup check on x64, a startup check only on arm64 |

- The dmg, deb and AppImage packages will be available from the release after v0.3.0. For v0.3.0, there is a zip for macOS and a tar.gz for Linux (x64 only).
- The files are not code-signed, so your system may ask for confirmation the first time you run elecxide.

To build from source, install [rustup](https://rustup.rs/) and run the command below. On Linux, install `libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig-dev` first (the Debian / Ubuntu names).

```powershell
cargo run --release -p app -- <file>
```

The repository does not contain Mozc. To use the bundled version in your own Windows build, run `python scripts/fetch-mozc.py` once (Python 3.9 or later). It downloads a fixed [mozc-emacs-standalone release](https://github.com/kurouna/mozc-emacs-standalone/releases) and checks its SHA-256. Without it, elecxide still builds and runs with the Windows IME.

## Keys and settings

| Key | Action |
|:---|:---|
| `M-x` | Find and run any command |
| `C-c s` | Open the settings sidebar |
| `C-c w` | Open the workspace and file tree |
| `C-c i` | Open the AI coding agent sidebar |
| `C-\` | Toggle Japanese input |

Settings are stored in `%APPDATA%\elecxide` (Windows), `~/Library/Application Support/elecxide` (macOS) or `$XDG_CONFIG_HOME/elecxide` (Linux, `~/.config/elecxide` by default). `M-x show-config` opens `config.json`, and `M-x show-keybinds-config` opens `keybinds.json`.

## License

[MIT License](LICENSE), Copyright (c) 2026-2027 elecxzy project. Notices for the bundled libraries, font and color themes are in [LICENSES-THIRD-PARTY.txt](LICENSES-THIRD-PARTY.txt). If you redistribute the binaries, include both files; if you include Mozc in the Windows version, include its whole `mozc` folder as well. See [the license section of the Japanese README](README.md#ライセンス) for details. Before you publish translations made with the PLaMo model, or use it commercially, read [its license notes](README.md#事前準備とライセンス上の注意) (in Japanese).
