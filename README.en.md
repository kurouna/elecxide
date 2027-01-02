# elecxide

[日本語](README.md)

[![Latest release](https://img.shields.io/github/v/release/kurouna/elecxide?label=release)](https://github.com/kurouna/elecxide/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Platform: Windows / macOS / Linux](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)

**A small, fast, native text editor for people who want Emacs keys.**  
It runs on Windows; the macOS and Linux builds are experimental. **[Download the latest release](https://github.com/kurouna/elecxide/releases/latest)**. Open source (MIT), in development.  
Written from scratch in Rust with [GPUI](https://www.gpui.rs/), in the spirit of [elecxzy](https://github.com/kurouna/elecxzy). The name is `elec` + the `x` of `xyzzy` + `oxide`.

> This page is a summary. The [Japanese README](README.md) is the full and authoritative one, and the documents in `docs/` are in Japanese.

**About 276 ms to start, about 73 MB of memory after starting**: about 3.9 times faster to start than the Electron-based elecxzy, with about a quarter of the memory (v0.2.0, [conditions and comparison](#performance-for-reference)).

**It is not Emacs**

- It does not run Emacs Lisp. Settings are JSON, and plugins are WebAssembly.
- The macOS and Linux builds are experimental: only automated tests and a start-up check have been run.
- Command names and default keys follow elecxzy. What differs, and what is missing, is listed in [docs/DIFFERENCES.md](docs/DIFFERENCES.md) (Japanese).

![The start page, with the most used keys and commands](docs/images/welcome.png)

Split windows with the same keys as Emacs (`C-x 2` / `C-x 3`).

![Three windows with HTML, Rust and Markdown, and the calculator in the minibuffer](docs/images/windows.png)

`M-x` completion shows what each command does, and its key.

![Searching for "buffer" in M-x: commands with their descriptions and keys](docs/images/commands.png)

## Features

- **Emacs-like editing**: default key bindings, `M-x`, keyboard macros, registers, rectangles, incremental search, regexp replace
- **Native drawing**: drawn on the GPU with GPUI; smooth scrolling in huge files, split windows, tabs, sidebars on both sides
- **Code**: highlighting and outline with tree-sitter, automatic indentation, `grep` and file search that follow `.gitignore`
- **Previews and tools**: Markdown / HTML / Mermaid previews, printing and PDF (with Edge or Chrome), diff, Git, calculator, shell
- **Japanese and extensions**: Mozc (bundled on Windows), local translation with PLaMo, WebAssembly plugins, a sidebar for AI coding agents

## Performance (for reference)

| Metric | elecxide 0.2.0 | elecxzy 1.3.1 | VS Code 1.151.1 | Zed 1.33.0 | Emacs 31.1 |
|:---|---:|---:|---:|---:|---:|
| Start until the text appears | **276 ms** | 1068 ms | 2048 ms | 575 ms | 400 ms |
| Open a 50 MB file | **297 ms** | 1173 ms | 2207 ms | 662 ms | 517 ms |
| Key press to screen | 17.4 ms | 31.7 ms | 15.6 ms | 31.1 ms | **14.1 ms** |
| Paste 1 MB | **16.3 ms** | 51.3 ms | 82.1 ms | 33.9 ms | 57.7 ms |
| Memory after start | 73 MB | 300 MB | 1433 MB | 126 MB | **29 MB** |
| Idle CPU (one core = 100%) | 1.68% | 0.92% | 5.54% | 3.86% | **0.05%** |

Bold marks the best value in each row. **These are reference values from one laptop.** The editors differ in how much they do, and results vary from run to run.

- **Machine and version**: Core i5-1335U, 16 GB of memory, Windows 11 Pro, on AC power. Measured with v0.2.0 on 2027-01-01 (not measured again with v0.3.0).
- **Method**: every editor starts with a throwaway profile, and is measured from outside, from the key press to the change on the screen. Medians of 5 starts, 3 openings of the 50 MB file, 100 key presses and 10 pastes. Memory and CPU are totals over all processes, measured once.
- **Resolution**: one frame (about 16.7 ms). The differences between elecxide, VS Code and Emacs in key presses are smaller than that.

See [all results](https://github.com/kurouna/elecxzy/blob/main/benchmark/compare/RESULTS.md), [how they are measured](https://github.com/kurouna/elecxzy/blob/main/benchmark/compare/README.md) (both in Japanese), and [the post on X](https://x.com/elecxzy/status/2139029040237527523).

## Installation

**[Download the latest release](https://github.com/kurouna/elecxide/releases/latest)** and choose the file for your system.

| OS | Package | Status |
|:---|:---|:---|
| **Windows** | Installer (no administrator rights needed), zip | Tested on a real machine |
| **macOS** | dmg (Apple silicon, Intel) | Experimental: automated tests and a start-up check only |
| **Linux** | deb, AppImage (x64, arm64) | Experimental: automated tests and a start-up check on x64, a start-up check only on arm64 |

- dmg, deb and AppImage come with the release after v0.3.0. v0.3.0 has a zip for macOS and a tar.gz for Linux (x64 only).
- The files are not code-signed, so your system may ask for confirmation the first time.

To build from source, install [rustup](https://rustup.rs/) and run the command below. On Linux, install `libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig-dev` first (the Debian / Ubuntu names).

```powershell
cargo run --release -p app -- <file>
```

## Keys and settings

| Key | Action |
|:---|:---|
| `M-x` | Search for and run any command |
| `C-c s` | Settings sidebar |
| `C-c w` | Workspace and file tree |
| `C-c i` | AI coding agent sidebar |
| `C-\` | Turn Japanese input on and off |

Settings are in `%APPDATA%\elecxide` (Windows), `~/Library/Application Support/elecxide` (macOS) or `$XDG_CONFIG_HOME/elecxide` (Linux, `~/.config/elecxide` by default). `M-x show-config` opens `config.json`, and `M-x show-keybinds-config` opens `keybinds.json`.

## License

[MIT License](LICENSE), Copyright (c) 2026-2027 elecxzy project. Notices for the bundled libraries, fonts and themes are in [LICENSES-THIRD-PARTY.txt](LICENSES-THIRD-PARTY.txt). If you redistribute the binaries, include both files; on Windows, include the `mozc` folder too. Read [the license section of the Japanese README](README.md#ライセンス) for details, and [the one on translation](README.md#事前準備とライセンス上の注意) before you publish or sell what the PLaMo model translates.
