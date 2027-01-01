/**
 * 字句だけを読む、平らな文法の形。言語ごとの違いは、同じフォルダの `<言語>.js` が渡す。
 *
 * 根は「トークンの並んだ行」の繰り返しで、どの並びも正しい。だから書きかけの本文でも色が崩れず、解析の表も小さい。
 * 文字列と注釈は、何の中にいるかを覚える `scanner/scanner.c` が読む。
 *
 * 直したら `scripts/generate-grammars.sh` で `parsers/` を作り直す。
 */

/**
 * - `word`, `type`: 名前と、型の名前の正規表現。予約語は `word` に当てはまること
 * - `keywords`, `constants`: 語の一覧。`null` ではなく、どの言語にも要る
 * - `operators`: 記号の正規表現か文字列
 * - `comment`: 行の終わりまでの注釈の始まり (正規表現)。無ければ省く
 * - `others`: そのほかのトークン。名前と規則
 * - `names`: `.` の後の名前の正規表現。省けば、`.` の後も見分けない
 * - `definers`: 次に来る名前を定義する予約語。`skips` は、その間に来てよいもの
 * - `namesKeywords`, `namesOperators`: 予約語や記号も、そのまま定義する名前に使えるか
 * - `hasCalls`: 名前のすぐ後の `(` で、関数を見分けるか
 * - `first`: 行の頭の名前に付ける、別の名前
 * - `lines`: 行の種類によって読み方を変えるなら、行の中身の規則。`rules` は、そのための規則
 */
module.exports = ({
  name, word, type, number, keywords, constants, operators, comment, others = {}, names, definers, skips, namesKeywords, namesOperators, hasCalls = true, first, lines, rules = {},
}) => {
  const has = {
    member: !!names,
    call: hasCalls,
    definition: !!definers,
    type: !!type,
    line_comment: !!comment,
  };
  const only = rules => Object.fromEntries(Object.entries(rules).filter(([rule]) => has[rule] !== false));

  return grammar({
    name,

    word: $ => $.identifier,

    extras: _ => [/[^\S\n]/],

    // 並びは `scanner.c` の `Kind` と同じ
    externals: $ => [
      $.string_start,
      $.string_text,
      $.escape,
      $.string_end,
      $.interpolation_start,
      $.interpolation_end,
      $._broken_string,
      $.block_comment,
      $.regex,
      '(', ')', '{', '}',
    ],

    rules: {
      // 行でまとめるのは、打つたびの読み直しで、変わっていない行を丸ごと使い回すため
      source: $ => seq(repeat($.line), optional($._tokens)),
      line: $ => seq(optional($._tokens), choice('\n', $._broken_string)),
      // `repeat1` で書くと、行の頭が繰り返しになる。tree-sitter は、その行を使い回せない
      _tokens: $ => lines ? lines($) : seq(first ? choice($._first, $._token) : $._token, repeat($._token)),
      ...(first ? { _first: $ => prec(1, alias($.identifier, $[first])) } : {}),

      ...rules,

      _token: $ => choice(
        ...Object.keys(only({ member: 0, call: 0, definition: 0, type: 0, line_comment: 0 })).map(rule => $[rule]),
        ...Object.keys(others).map(rule => $[rule]),
        $.keyword,
        $.constant,
        $.identifier,
        $.number,
        $.operator,
        $.string_start,
        $.string_text,
        $.escape,
        $.string_end,
        $.interpolation_start,
        $.interpolation_end,
        $.block_comment,
        $.regex,
        '(', ')', '[', ']', '{', '}', ',', ';', ':', '.', '\\',
        $._other,
      ),

      ...only({
        // 隣の字を見れば意味の分かる名前。続きが無くても誤りにならないよう、どれも、ばらばらのトークンとしても読める。
        // 問い合わせで隣を見ると、平らな木では、見えている所だけでなく本文全体をたどることになる
        member: $ => prec.right(seq('.', field('name', $.name), optional(field('call', '(')))),
        call: $ => prec(1, seq(field('name', $.identifier), '(')),
        definition: $ => {
          const definer = alias(choice(...(definers ?? [])), $.keyword);
          const named = [$.identifier, ...(namesKeywords ? [$.keyword] : []), ...(namesOperators ? [$.operator] : [])];
          const name = named.length > 1 ? choice(...named) : named[0];
          const plain = prec(1, seq(definer, field('name', name)));
          // 間の語を読んだら、名前が無くても誤りにしない
          const apart = skip => prec.right(1, seq(definer, skip, optional(field('name', name))));
          return skips ? choice(plain, ...skips($).map(apart)) : plain;
        },
        type: _ => type,
        line_comment: _ => token(prec(1, comment)),
      }),

      // `.` のすぐ後なら、`default` も `open` も名前
      ...(names ? { name: _ => token.immediate(prec(1, names)) } : {}),

      keyword: _ => choice(...keywords),
      constant: _ => choice(...constants),
      identifier: _ => word,
      number: _ => number,
      // 同じ長さなら先に書いた規則が勝つ。`prec` を付けると、長さより優先される
      ...Object.fromEntries(Object.entries(others).map(([rule, content]) => [rule, _ => content])),
      operator: _ => operators,

      // どれでもない字。誤りにすると、読み直しを探すのに時間がかかる
      _other: _ => token(prec(-2, /[^\s]/)),
    },
  });
};

/** 空白で区切った語の一覧。 */
module.exports.words = text => text.trim().split(/\s+/);

/** ASCII でない字も、名前に使える。 */
module.exports.LOWER = /([a-z_]|[^\x00-\x7F])([A-Za-z0-9_]|[^\x00-\x7F])*/;
module.exports.UPPER = /[A-Z]([A-Za-z0-9_]|[^\x00-\x7F])*/;
module.exports.ANY = /([A-Za-z_]|[^\x00-\x7F])([A-Za-z0-9_]|[^\x00-\x7F])*/;
