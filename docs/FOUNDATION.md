# 骨組みの作り直し (設計案)

一通り作って分かった弱点を、骨組みから直す。本文の木・計算の部品・コマンドの中身・テストは残す。
終わったら内容を `ARCHITECTURE.md` に移し、このファイルは消す。

## 直す理由

| # | 今の問題 | 困る機能 |
|:--|:---|:---|
| 1 | 設定の表が `editor::Options` しか扱えず、配色・フォント・入力エンジンは起動時に 1 度読むだけ | `set-theme` の試し見、色の上書き、設定画面、演出の切り替え |
| 2 | `Frame` はペインと最下行だけ。押せるのは本文とつまみだけ | タブ、サイドバー、モードラインのクリック、境目のドラッグ、ファイルのドロップ |
| 3 | 段の中身は本文そのもの。変換中の文字だけ特別扱い | 補完の薄い文字、diff の行揃え、AI の編集案 |
| 4 | キーの層は一覧のバッファしか持てない (`Listing.layer`)。読み取り専用はバッファ全体だけ | 対話シェル (出力だけ保護) |
| 5 | 画面全体が 1 枚の `canvas`。動きの仕組みが無い | カーソルの演出、CRT |
| 6 | `Editor` が 41 個の状態を 1 か所に持ち、`host_event` が全機能の返事を知っている | 機能を足すたびに `Editor` が太る |

## 新しい依存の向き

```
app → ui-gpui → { host, effects }     host → { editor, syntax, platform }
editor → { transform, settings, style }    syntax → { text, style }
settings → style    effects → style    transform → text → constants
```

- `style` (新): `Face`、`Color`、`Style`、`Theme` と組み込みの配色。`syntax → editor` の依存が消える。
- `settings` (新): 全設定の型 `Settings` と、その表 `SETTINGS`。どの層の設定もここだけに書く。
- `effects` (新): 演出の動きの計算。時間とカーソルの位置を受けて、描く図形の列を返す。gpui を知らない。

## A. 状態の分割

- **機能の状態は、その機能のファイルだけが持つ。** `Editor` は型で引く棚 `Features` を 1 つ持つ。
  `c.editor.feature::<Grep>()` の `Grep` は `commands/grep.rs` の外から名前が見えないので、ほかの機能は触れない。
  移すもの: grep、project、dabbrev、直前の貼り付け、レジスタ、`expand-region` の控え、検索の履歴、マクロの記録。
- **裏の仕事の返事は、頼んだ側が受け口を渡す。** `editor.start(task, on_reply)`。`Editor` は「番号 → 受け口の関数」だけを持ち、
  `HostEvent::Reply(番号, Reply)` を中身を見ずに渡す。`Reply` は仕事の種類ごとの enum。最後の返事か取りやめで受け口を消す。
- 残りは役割ごとの構造体にまとめる: `Buffers` (本文、最近の順、色)、`Windows`、`Keyboard` (キー列、前置引数、`C-q`、直前のコマンド)、
  `FileJobs` (開く・保存・名前の変更・衝突・終了待ち)、`Notes` (エコー、失敗、飛んだ先)。

## B. 設定

- `Settings` は項目ごとに型のある構造体。`SETTINGS` は 1 項目 1 行: 名前 (`config.json`)、コマンドの名前、見出し、分類、説明、
  種類 (`Flag`、`Number{min,max,step,unit}`、`Text`、`Choice(候補)`、`Theme`、`Font`、`Folder`)。
  読み込み・検査・`set-` `get-` 切り替え・設定画面は、この表だけから作る。
- `Editor` が `Arc<Settings>` を持つただ 1 人の持ち主。変えるときは丸ごと差し替える。`host` と UI は、毎回の処理の後に前に見た
  `Arc` と比べ、違えば自分に関わる項目を反映する。知らせる仕組みは作らない。
- **試し見**: `editor.preview_settings(Some(..))` で一時的に差し替える。ミニバッファを閉じると必ず戻る。書き残すのは確定したときだけ。
- 配色は `extends` で親を継ぎ、違いだけを書く。elecxzy の 16 種を入れる。
- 色の上書きは `color-config.json` に配色ごとに持つ (`{"nord": {"ui": {"background": "#…"}}}`)。配色を替えても消えない。
- CRT は `auto / on / off`。`auto` は配色が望むかに従う (elecxzy は配色を替えるたびに設定を書き換える)。
- **フォントはバッファごと。** `Buffer.font: Option<String>`。`Host::measure(family) -> Rc<dyn TextMeasure>`。大きさは全体で 1 つなので、段の高さは揃ったまま。

## C. 画面

- `Windows` は本文のペインの木 `Layout` に加え、左右の `Dock { width, layout: Option<Layout> }` を持つ。サイドバーは「dock に置いたペイン」で、
  同じ `WindowId`・`View`・バッファを使う。移動・検索・スクロール・マウスは本文と同じ道を通る。
- 縦に積めば同じ側に何枚でも出せる。左右も同時に出せる。`Layout` を使い回すので、割合の変更も同じ計算。
- `active` は入力先 (サイドバーのこともある)、`main` は最後に選んだ本文のペイン。ファイルを開く・分ける・閉じるは `main` に働く。
  winner・`C-x o`・`C-x 1` はサイドバーに触らない。
- サイドバーは表の 1 行 `PanelSpec { name, side, layer, stamp, build }`。`build(&Editor) -> Page`。見えている間だけ、
  `stamp` (元の状態の版) が変わったときに作り直す。
- 開け閉めは 1 つの規則: 隠れている → 出して入力先に。出ているが入力先でない → 入力先に。入力先 → 隠す。`q` は隠す。`C-g` は本文へ戻るだけ。
- **押せる所は `Frame` が持つ。** モードラインとタブは `Segment { text, action: Option<Action> }` の並び。`Action` は `Command(名前)`、`Show(バッファ)`、`Close(バッファ)`。
  UI は当たった `Action` を `Input::Press` で返すだけで、意味を知らない。
- 境目は `Frame.borders: Vec<Border { id, axis, rect }>`。UI は `Input::DragBorder { id, x, y }` を返す。
- 右クリック、横のホイール、ファイルのドロップも `Input` に足す。
- 最初に作るサイドバー: ブックマーク、最近のファイル、キルリング、レジスタ (どれも行の並びだけ)。タブの帯も作る。

## D. 差し込み

本文に無い文字を段に混ぜる仕組みを 1 つにする。

- `Inlay { at, text, face, side }`。`text` は改行を含んでよい。1 行の中の薄い文字も、diff の空の段も、消えた行の表示も同じもの。
- `side` はカーソルとの前後: `Before` (カーソルは文字の後ろ。行の上に足す段)、`After` (カーソルは文字の前。補完の薄い文字)、`Caret(n)` (文字の中。変換中の文字)。
- 画面の位置は `Place { at, within }`。`within` は `at` にある差し込みの何バイト目か。辞書順で全順序になる。段の始まりと終わり、上端の錨はこれで持つ。
- `Rows` は「本文 + 差し込み」をつないだ文字列を 8 KB の区切りごとに作り、改行と折り返しで切る。差し込みが無い区切りは今と同じ道。
- カーソルは差し込みの中に入らない。`C-n` は差し込みだけの段を飛ばす。
- `Frame.Row` は、つないだ後の文字と、本文でない範囲 `inserted` を持つ。
- `insert_preedit` と `split` は消える。
- 飛び先のラベル (avy) は文字をずらさない重ね書きなので、`overlays` として残す。
- 最初の利用者: 変換中の文字と、`completion-preview-mode`。

## E. バッファごとのキーと保護

- `Layer` を enum から名前 (`&'static str` の newtype) に替え、使う機能のファイルで定義する。標準のキー割り当て (JSON) と名前が合うかは試験で見る。
- `Buffer.layer: Option<Layer>`。`Listing` は行き先だけを持つ。`next-error` の対象かは `Listing.is_results`。
- `Buffer.protected: Vec<Span>`。`Doc::edit` は、保護した範囲に掛かる編集を丸ごと断って印を付け、dispatcher が "Text is read-only" と知らせる。

## F. 描画と演出

- UI は gpui のビューを 2 枚重ねる。下は本文 (`cached`。変わったときだけ描く)、上は演出。演出が動いても下は描き直さない。
- `effects::Effect` は `moved(前, 今)`・`step(経過) -> 続くか`・`shapes(&mut Vec<Shape>)`。`Shape` は光・線・矩形・輪郭。
- `step` が false を返したら次の画面更新を頼まない。何もしていないときの CPU は今と同じ。OS の「動きを減らす」に従う。
- 最初の 3 種: Light Particle、Cyber Trace、Elenyan。
- `canvas` を自前の `Element` に替え、AccessKit に役割と内容 (今の行、候補、エコー) を渡す。

## 作る順

A → E → B → C → D → F。各段階で全テストを通して commit する。
