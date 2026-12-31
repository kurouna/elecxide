# プラグイン

elecxide は、小さなプラグインで `M-x` のコマンドを増やせます。プラグインは WebAssembly のファイルで、今のバッファの本文を受け取り、どう変えるかを返します。書く言語は問いません。

## 有効にする

プラグインは**既定で無効**です。`M-x enable-plugins` (または `config.json` の `"enablePlugins": true`) で有効にします。

有効にすると、`config.json` と同じフォルダにある `plugins` フォルダの `.wasm` と `.wat` のファイルを、裏で読みます。フォルダは `M-x open-plugins-folder` で開けます。初めて有効にしたときは、フォルダと見本 (`hello-world.wat`) ができるので、`M-x hello-world` で試せます。

| コマンド | 働き |
|:---|:---|
| `enable-plugins` / `disable-plugins` / `toggle-plugins` | 有効か無効にする |
| `reload-plugins` | フォルダを読み直す。ファイルを書き換えたら実行する |
| `debug-plugins` | 読み直して、ファイルごとの結果を `*Plugin Report*` に出す。誤りの全文も読める |
| `open-plugins-folder` | フォルダを OS のファイルの一覧で開く |
| `set-plugin-timeout` / `get-plugin-timeout` | 1 回の実行を待つ秒数 (1〜60、既定は 5) |

プラグインのコマンドは、組み込みのコマンドと同じように使えます。

- `keybinds.json` でキーに割り当てられます (`"C-c h": "hello-world"`)。
- キーボードマクロの中でも使えます。マクロは、プラグインが終わってから次へ進みます。
- 加えた変更は、`C-/` 1 回で元に戻ります。
- 待っている間も編集でき、`C-g` でやめられます。動かせるのは 1 度に 1 つです。
- 読み取り専用のバッファでは使えません。

## 作り方

### 1. `.wat` で書く

`.wat` は WebAssembly の文字の形で、道具が無くても書けます。カーソルの所に挨拶を入れるプラグインは、次のとおりです。

```wat
(module
  (memory (export "memory") 1)

  ;; 名乗り。\22 は二重引用符
  (data (i32.const 0) "{\22commands\22:[{\22name\22:\22greet\22,\22description\22:\22Insert a greeting\22}]}")
  ;; 返すもの。describe と run の最後の 65 と 26 は、この 2 つの文字列のバイト数。文を変えたら数え直す
  (data (i32.const 256) "{\22edits\22:[{\22text\22:\22Hi!\22}]}")

  (func (export "abi") (result i32) (i32.const 1))

  ;; 入力を書く所。最初の 1 ページ (65536 バイト) の後に、足りるだけ広げる
  (func (export "alloc") (param $len i32) (result i32)
    (drop (memory.grow (i32.add (i32.shr_u (local.get $len) (i32.const 16)) (i32.const 1))))
    (i32.const 65536))

  ;; 番地を上の 32 ビットに、長さを下の 32 ビットに入れて返す
  (func (export "describe") (result i64)
    (i64.or (i64.shl (i64.const 0) (i64.const 32)) (i64.const 65)))
  (func (export "run") (param $at i32) (param $len i32) (result i64)
    (i64.or (i64.shl (i64.const 256) (i64.const 32)) (i64.const 26))))
```

これを `plugins` フォルダに `greet.wat` として置き、`M-x reload-plugins` の後、`M-x greet` で試せます。

### 2. Rust で書く

見本は [`examples/plugins/shout`](../examples/plugins/shout) にあります。選んだ文字を大文字にする `shout` と、文字を数える `count-letters` の 2 つのコマンドを足します。

```
rustup target add wasm32-unknown-unknown
cd examples/plugins/shout
cargo build --release --target wasm32-unknown-unknown
```

できた `target/wasm32-unknown-unknown/release/shout.wasm` を `plugins` フォルダに置き、`M-x reload-plugins` を実行します。

- `src/lib.rs` は文字列の受け渡しだけで、そのまま使い回せます。書き換えるのは `src/shout.rs` です。
- 使えるのは `wasm32-unknown-unknown` だけです。`wasm32-wasip1` などは外の関数を求めるので、断られます。
- `std::fs`、`std::time`、乱数、スレッドは使えません。

ほかの言語でも、外の関数を求めない素のモジュールを作れれば使えます。

## 約束 (ABI 1)

モジュールは、次の 5 つを export します。1 つでも無いか、形が違えば、読み込むときに断ります。**import は 1 つもできません。**

| export | 形 | 働き |
|:---|:---|:---|
| `memory` | メモリ | 文字列を受け渡す所 |
| `abi` | `() -> i32` | この約束の版。`1` を返す |
| `alloc` | `(len: i32) -> i32` | 入力を書く `len` バイトを用意し、その番地を返す |
| `describe` | `() -> i64` | 名乗りの JSON を返す |
| `run` | `(at: i32, len: i32) -> i64` | 入力の JSON を受けて、結果の JSON を返す |

- 文字列はすべて UTF-8 の JSON です。返すときは、番地を上の 32 ビット、長さ (バイト) を下の 32 ビットに入れた `i64` にします。
- 呼ばれるたびに、まっさらなメモリから始まります。前の呼び出しのことは残らないので、用意した所を返す (`free`) 必要もありません。
- 読み込むときは `abi`、`describe` の順に、実行するときは `alloc`、`run` の順に呼びます。
- **位置は、本文の頭からの UTF-8 のバイト数**です。「あ」は 3 バイトです。文字の途中は指せません。
- 本文の改行は、ファイルの改行が何でも `\n` です。
- 知らない欄を書くと誤りになります。`null` の欄は、書かないのと同じです。

### 名乗り (`describe`)

```json
{
  "name": "Shout",
  "version": "1.0.0",
  "commands": [
    { "name": "shout", "description": "Uppercase the selection, or the whole text" }
  ]
}
```

`commands` は 1 つ以上要ります。コマンドの名前は、小文字の英字で始まる、英小文字と数字と `-` の 64 文字までで、`-` では終われません。`description` は 200 文字までです。`name`、`version`、`description` は省けます。

組み込みのコマンドは置き換えられません。同じ名前のコマンドが 2 つのファイルにあれば、ファイル名の順で先のものを使います。

### 入力 (`run`)

| 欄 | 中身 |
|:---|:---|
| `command` | 実行したコマンドの名前 |
| `text` | バッファの全文 |
| `cursor` | カーソルの位置 |
| `selection` | 選んでいる範囲 `{ "start", "end" }`。無ければ `null` |
| `fileName` | フォルダを除いたファイル名。無ければ `null` |
| `language` | メジャーモードの名前 (`"Rust"`、`"Markdown"`、`"Text"` など) |

### 結果 (`run`)

どの欄も省けます。`{}` なら何もしません。

| 欄 | 中身 |
|:---|:---|
| `edits` | 変える所の並び `[{ "start", "end", "text" }]`。位置はすべて、受け取った本文でのもの。順は問わないが、重なってはいけない |
| `cursor` | 変えた後の本文での、カーソルの位置。省くと、元の所に付いて動く。待っている間に、使う人が本文を変えるかカーソルを動かしていれば、`cursor` も `mark` も使わない |
| `mark` | 変えた後の本文での、選択のもう一方の端。`cursor` と一緒に書くと、その間を選ぶ。`mark` だけを書くと誤り |
| `message` | エコー行に出す 1 行 (500 文字まで) |
| `error` | できなかった理由。書くと、ほかの欄は使わず、本文も変えない |

編集には `text` が必ず要ります。`start` と `end` は、両方書くか、両方省きます。両方省いた編集は、選んでいる文字と入れ替わるか、選択が無ければカーソルの所に入ります。カーソルは、その後ろに動きます。

全文を書き直して返しても構いません。実際に変わった所だけを加えるので、ほかのペインやマークの位置は保たれます。

待っている間に本文が変わっていたときは、離れた所の変更なら位置をずらして加えます。同じ所が変わっていれば、何もせずに知らせます。

## 守りと上限

プラグインにできるのは計算だけです。外の関数を 1 つも渡さないので、ファイル、通信、時計、乱数、環境変数、ほかのバッファには触れられません。受け取るのは、使う人が実行した時点の、今のバッファの写しだけです。無限に繰り返したり、落ちたり、でたらめを返したりしても、編集器は止まらず、本文は変わりません。

ただし、返した編集は本文に加わります。信用できないプラグインの結果は、保存する前に確かめてください。

| 上限 | 値 |
|:---|:---|
| 1 回の実行 | `pluginTimeout` 秒 (既定 5 秒) |
| 機械語に直す時間 | 30 秒 |
| 同時に機械語に直す数 | 4 つ。30 秒を過ぎて裏で続いているものも数える |
| 名乗り | 3 秒、JSON は 256 KB |
| 使えるメモリ | 256 MB |
| 渡せる本文 | 16 MB |
| 返せる JSON | 64 MB、その中の値は約 20 万個 |
| ファイル 1 つの大きさ | 4 MB |
| 読むファイル | 100 個 |
| 1 つのファイルのコマンド | 100 個 |

- 読むのは `plugins` フォルダのすぐ下のファイルだけで、中のリンクはたどりません。ネットワークの上のフォルダは使いません。
- 無効の間は、フォルダも見ず、WebAssembly を動かす仕組みも作りません。`M-x disable-plugins` で、使っていたメモリを手放します。

## 動かないとき

`M-x debug-plugins` が、ファイルごとの結果を出します。

| 知らせ | わけ |
|:---|:---|
| `It imports …, but a plugin cannot import anything` | 外の関数を求めている。Rust なら、ターゲットが `wasm32-unknown-unknown` かを確かめる |
| `It does not export the function …` | 約束の関数が無いか、引数や結果の形が違う |
| `It is written for plugin ABI …` | 約束の版が違う |
| `It crashed (unreachable)` | プログラムが落ちた。Rust の `panic!` もこうなる |
| `It took over … s to compile` | 組み立てが複雑すぎる。直す仕事は途中で止められないので、終わるまで裏で動き続ける。編集には響かない |
| `Too many plugins that took too long are still being compiled` | 上のものが 4 つ続いている。終わるのを待つか、そのファイルを外して編集器を起こし直す |
| `It did not finish within … s` | 時間切れ。長く掛かる仕事なら `M-x set-plugin-timeout` で延ばす |
| `An edit of … is outside the text or splits a character` | 位置が本文の外か、文字の途中を指している。文字数ではなくバイト数で数える |
