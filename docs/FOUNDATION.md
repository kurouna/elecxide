# 骨組みの作り直し (設計案)

一通り作って分かった弱点を、骨組みから直す。本文の木・計算の部品・コマンドの中身・テストは残す。
終わったら内容を `ARCHITECTURE.md` に移し、このファイルは消す。

## 方針

elecxzy を元の仕様とするが、完全な再現は目標にしない。Emacs の操作感と UI/UX を保ちながら、細かい仕様は gpuixzy にとって
いちばん良い形を選ぶ。変えた点は、理由と一緒に下の表に残す。操作感が大きく変わるものは、変える前に相談する。

| 変えたこと | 理由 |
|:---|:---|
| 色の上書きを配色ごとに持つ | 配色を替えても自分の色が消えない |
| CRT は配色の望みに従う `auto` を持つ | 配色を替えるたびに設定を書き換えなくて済む |
| 補完の薄い文字は、続く文字を右へずらす | 変換中の文字と同じ仕組みで済み、後ろの文字と重ならない |
| Elenyan は動き終えたら静止する | 何もしていないときに CPU を使わない |
| CRT の文字のにじみは作らない | gpui 0.3.0 に文字のぼかしが無い |
| diff は 2 つのペインで見せる | 移動・検索・コピーが本文と同じに使える |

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

- **機能の状態は、その機能のファイルだけが持つ。** `Editor.features: Features` は機能ごとの構造体を並べただけのもの。各構造体の
  フィールドは非公開なので、ほかの機能は触れない。(型で引く棚は、取り出すと `Editor` 全体を借りるのでやめた)
- **裏の仕事の返事は、頼んだ側が受け口を渡す。** `editor.start(task, 受け口)`。受け口は `fn(&mut Editor, Request, Reply)`。
  `HostEvent::Reply { request, reply, done }` を、中身を見ずに渡す。`done` か取りやめで受け口を消す。
- バッファに属する仕事は `owner` を渡す。バッファを消すと取りやめになる。
- 残りは役割ごとにまとめる: `Buffers`、`Windows`、`Keyboard`、`FileJobs`、`Notes`。
- バッファが消えたことは `Features::forget(id)` の 1 か所から伝える。

## B. 設定

- `Settings` は項目ごとに型のある構造体。`SETTINGS` は 1 項目 1 行: 名前 (`config.json`)、コマンドの名前、見出し、分類、説明、
  `depends_on`、種類 (`Flag`、`Number{min,max,step,unit}`、`Text`、`Choice`、`Fonts`、`Folder`、`Folders`、`Color`)。
  読み込み・検査・`set-` `get-` 切り替え・設定画面は、この表だけから作る。
- 持ち主は `Editor` だけ。`host` と UI は、入力を 1 つ処理するたびに、前に反映した設定と**値で**比べ、違えば自分に関わる項目を
  反映する。版の番号は持たない (比べるのは数十の値だけで、番号の上げ忘れが起こらない)。
  UI の順は決めておく: 処理 → 文字の寸法 → `Resize` → `Frame`。
- **試し見**は本物を書き換えない。`Mode::Prompt` が重ねる値を持ち、`editor.settings()` が重ねて返す (`configured()` は重ねない。
  変換エンジンのように、選んでいるだけでは替えたくないものが使う)。問いを閉じれば必ず消え、
  その間に別の所から設定が変わっても失われない。
- 配色は `extends` で親を継ぎ、違いだけを書く。`Theme::is_dark()` を持ち、diff の地の色や読みにくい色の置き換えは配色から導く。
- 地の色に埋もれる文字 (明るさの比が 3 未満) は、ふつうの文字の色で出す。使う人が地の色を替えても読める。
- elecxzy の Default (空色) は `classic` と呼ぶ。`default-theme` は標準の配色に戻すコマンドにする。
- 色の上書きは `color-config.json` に配色ごとに持つ。配色を替えても消えない。
- CRT は `auto / on / off`。古い `true / false` も読む。
- (D で) **フォントはバッファごと。** 代わりを順に並べた列。大きさは全体で 1 つなので、段の高さは揃ったまま。

## C. 画面

- サイドバーは「左右の `Dock` に置いたペイン」。本文と同じ `WindowId`・`View`・バッファを使い、移動・検索・スクロール・マウスは同じ道を通る。
  縦に積めば同じ側に何枚でも出せる。左右も同時に出せる。
- **選ぶ道は 2 つだけ**: `focus()` は打鍵を受けるペイン (サイドバーのこともある)、`target()` は最後に選んだ本文のペイン。
  サイドバーのペインは専用で、`Windows::show` にほかのバッファを渡すと `target()` に出す。
- winner・`C-x o`・`C-x 1` は本文の木だけを見る。サイドバーは `Configuration` に入れない。
- `BufferKind::Panel` は、バッファの一覧、最近の順、保存、外 (MCP) から見えない。
- サイドバーは表の 1 行 `PanelSpec { name, title, side, layer, stamp, build, select }`。
  - `build(&Editor, &PanelState) -> Page`。`PanelState` は開いている枝などを持つ。
  - `Page` の行は **key** を持つ。作り直したときは、key でカーソルと上端を戻す。
  - `stamp` は元の状態の版。`target()` のバッファに追随するものは、その番号と版も入れる。
  - `select(key, Preview | Commit)`。試し見は `target()` の見え方を控え、やめれば戻す (ミニバッファの試し見と同じ仕組み)。
- 開け閉めは 1 つの規則: 隠れている → 出して選ぶ。出ている → 選ぶ。選んでいる → 隠す。`q` は隠す。`C-g` は本文へ戻るだけ。
- **押せる所は `Frame` が持つ。** `Segment { text, face, hint, action }`。`Action` は `Command(名前)`、`Show`、`Close`、`Setting(名前)`。
  本文の行にも `(範囲, Action)` を付けられる (設定画面のスイッチなど)。UI は `Input::Press { window, action, button }` を返すだけ。
  変換中・キー列の途中・問いの途中にどうするかは dispatcher が 1 か所で決める。
- タブは `Tab { buffer, title, face, hint, is_modified }`。並び順は `Editor` が持ち、`Input::MoveTab` で変わる。
- 境目は `Frame.borders`、UI は `Input::DragBorder` を返す。右クリック、横のホイール、ファイルのドロップも `Input` に足す。
- 最初に作るサイドバー: ブックマーク、最近のファイル、キルリング、レジスタ。タブの帯も作る。

## D. 差し込み

本文に無いものを画面に混ぜる仕組みは 2 つだけ。持ち主はビューで、位置は `Marker`。

- **行の中の文字** `Inline { at, text, face, caret }`。改行を含まない。変換中の文字、補完の薄い文字。行の文字とつないでから折り返す。
- **段** `Block { line, side: Above | Below, rows }`。1 行の前か後ろに足す段。diff の空の段、消えた行、複数行の提案の 2 行目から。
  折り返しの対象にしない。段の番号で数える。
- `Rows` を作るのは `editor.rows(window)` の 1 か所だけ。描画・クリック・移動・スクロールが必ず同じ段を見る。
- 段の位置は `RowKey { line, part: Above(n) | Text(行の中の、つないだ後のバイト) | Below(n) }`。書いた順がそのまま上下の順になる。
  上端の錨もこれで持ち、使う前に必ず `rows.floor(key)` で今ある段に丸める。
- つないだ文字と本文の位置の対応は、`Line` の 2 つの関数 (`to_text` / `from_text`) だけが知る。
- カーソルは差し込みの中に入らず、足した段は飛ばす。
- 折り返さないときの「行の番号の引き算」は、段の数を足した式にする (`Block` は行の順に並べ、個数の累計を持つ)。
- `Row` は段全体の地の色 `tint` と、行番号の横の印 `mark` を持つ。
- 飛び先のラベル (avy) は文字をずらさない重ね書きなので、`overlays` として残す。
- **高さの違う段は入れない。** プレビューは別の中身 `Body::Document`。`WindowFrame.body` を enum にしておく。
- **diff は 2 つのペイン。** `Block` で段を揃え、`Windows` の `link` で同じ段の番号へ一緒に送る。
- 最初の利用者: 変換中の文字と、`completion-preview-mode`。

## E. バッファごとのキーと保護

- `Layer` を enum から名前 (`&'static str` の newtype) に替え、使う機能のファイルで定義する。標準のキー割り当て (JSON) と名前が合うかは試験で見る。
- `Buffer.layer: Option<Layer>`。`Listing` は行き先だけを持つ。
- `Buffer.protected: Vec<Span>`。使う人の編集は `Doc::edit` で、1 つでも掛かれば丸ごと断る (外からの編集もここを通る)。
  範囲の頭に入れるのは断り、終わりに続けて打つのは断らない。
- 持ち主は `write_as_owner` で書く。守った時と持ち主が書いた時に undo の記録を捨てるので、undo で範囲が崩れることは無い。

## F. 描画と演出

- UI は gpui のビューを 2 枚重ねる。下は本文 (`cached`)、上はカーソルと演出。`Frame` が変わったときだけ下に知らせる。
- カーソルは上の層に描く。点滅と滑らかな移動で本文を描き直さない。
- `effects::Effect` は `moved(&Scene, 前, 今)`・`step(経過) -> Frame | After(時間) | Stop`・`shapes(&mut Vec<Shape>)`。
  `Scene` はペインの矩形、スクロール、行の高さ、地の色、動いた理由。位置は本文の座標なので、スクロールは動きと見なさない。
  `Shape` は光・線・矩形・輪郭・塗った多角形・文字。ペインの矩形で切り抜き、ペインを移ったら始めからにする。
- 何もしていないときは止まる。Elenyan も動き終えたら静止し、眠るのは `After` で 1 度だけ起きて描く。
- OS の「動きを減らす」に従う。
- 最初の 3 種: Light Particle、Cyber Trace、Elenyan。
- `canvas` を自前の `Element` に替え、AccessKit に役割と内容 (今の行、候補、エコー) を渡す。
- CRT の文字のにじみは、gpui 0.3.0 に文字のぼかしが無いので作らない。走査線と周辺の暗がりだけにする。

## 作る順

A → E → B → D → C → F。各段階で全テストを通して commit する。D を C より先にするのは、サイドバーのマウスとスクロールを
2 度書かないため。

## レビューで変えたこと

別のモデル (Fable 5.2、Sonnet 5.6) の指摘による。型で引く棚をやめる、返事に `done` と `owner`、設定の比較を番号で、試し見を重ねる形に、
差し込みを行の中と段に分ける、`Rows` を作る所を 1 つに、サイドバーのペインを専用に、行の key、保護を `Buffer::apply` で、
カーソルを上の層に、`Scene` と `After`。
