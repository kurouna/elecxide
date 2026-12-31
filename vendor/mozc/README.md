# 同梱している Mozc

| | |
|:---|:---|
| 配布元 | https://github.com/kurouna/mozc-emacs-standalone |
| 版 | v0.2.6354 (`mozc-emacs-standalone-v0.2.6354-win-x64.zip`) |
| zip の SHA-256 | `fac0c0ee3bfb304165e17af11aa2169b8b67d6745c4dbcbcdc196bcbc393ebfb` |
| exe の SHA-256 | `b6bbb95916c2f6277c65ec0f1703c811afe27b18019553c49c2fb563c868d7fc` |

中身は配布されている zip のまま。更新するときは、`mozc_emacs_helper.exe` と `LICENSES/` を新しい zip のものに置き換え、この表を直して
`cargo test -p host input_method` を通す。

実行ファイルを配るときは、このフォルダを `mozc` という名前で `elecxide.exe` の隣に置く。
