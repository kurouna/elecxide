const flat = require('./flat.js');

module.exports = flat({
  name: 'flat_ocaml',
  word: /([a-z_]|[^\x00-\x7F])([A-Za-z0-9_']|[^\x00-\x7F])*/,
  // モジュールと構築子
  type: /[A-Z]([A-Za-z0-9_']|[^\x00-\x7F])*/,
  names: /([a-z_]|[^\x00-\x7F])([A-Za-z0-9_']|[^\x00-\x7F])*/,
  definers: ['type'],
  // `type nonrec ('a, 'b) t`
  skips: $ => {
    const nonrec = alias('nonrec', $.keyword);
    return [nonrec, $.type_parameter, seq(nonrec, $.type_parameter)];
  },
  keywords: flat.words(`
    and as assert begin class constraint do done downto effect else end exception external for fun function functor if in
    include inherit initializer lazy let match method module mutable new nonrec object of open or private rec sig struct
    then to try type val virtual when while with asr land lor lsl lsr lxor mod
  `),
  constants: ['true', 'false'],
  number: token(choice(
    /0[xX][0-9A-Fa-f][0-9A-Fa-f_]*(\.[0-9A-Fa-f_]*)?([pP][+-]?[0-9][0-9_]*)?[lLn]?/,
    /0[oO][0-7][0-7_]*[lLn]?/,
    /0[bB][01][01_]*[lLn]?/,
    // `1.` も小数
    /[0-9][0-9_]*(\.[0-9_]*)?([eE][+-]?[0-9][0-9_]*)?[lLn]?/,
  )),
  operators: token(choice(/[-+*=<>!&|^~?%$@]+/, /[-+*=<>^@]+\./, '/', '/.', '..', '::', ':=', ':>')),
  others: {
    builtin_type: choice(...flat.words('array bool bytes char exn float int int32 int64 list nativeint option string unit')),
    character: /'([^'\\\n]|\\[^\n][0-9A-Fa-f]*)'/,
    type_parameter: token(choice(/[-+]?'[A-Za-z_][A-Za-z0-9_]*/, /\([-+]?'[A-Za-z_][A-Za-z0-9_]*(,[ ]*[-+]?'[A-Za-z_][A-Za-z0-9_]*)*\)/)),
    // 名前の付いた引数
    label: /[~?][a-z_][A-Za-z0-9_']*:?/,
    attribute: /\[(@{1,3}|%{1,2})[A-Za-z_][A-Za-z0-9_.]*/,
  },
});
