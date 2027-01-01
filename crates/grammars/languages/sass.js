const flat = require('./flat.js');

const NAME = /-{0,2}([A-Za-z_]|[^\x00-\x7F])([A-Za-z0-9_-]|[^\x00-\x7F])*/;
const DEFINERS = ['@mixin', '@include', '@function'];

// 字下げで書く Sass。行の初めで、セレクターの行か、そうでない行かが決まる。名前の意味は、それで変わる。
module.exports = flat({
  name: 'flat_sass',
  word: NAME,
  names: NAME,
  definers: DEFINERS,
  keywords: [...DEFINERS, ...flat.words('and or not only if else from through to in as with')],
  constants: flat.words('true false null'),
  number: /([0-9]+(\.[0-9]+)?|\.[0-9]+)([eE][+-]?[0-9]+)?(%|[A-Za-z]+)?/,
  operators: /[-+*\/=<>!|^~%]+/,
  others: {
    at_rule: /@[A-Za-z-]+/,
    // `!default`
    flag: /![A-Za-z]+/,
    variable: /\$([A-Za-z_-]|[^\x00-\x7F])([A-Za-z0-9_-]|[^\x00-\x7F])*/,
    placeholder: /%[A-Za-z_-][A-Za-z0-9_-]*/,
    pseudo: /::?-?[A-Za-z][A-Za-z-]*/,
    parent: '&',
    hash: /#[A-Za-z0-9_-]+/,
    hole: '#{',
    // 引用符で囲まない番地。中の `//` は注釈ではない
    address: /url\([^"'#$\s)][^\s)]*\)/,
  },
  lines: $ => choice(
    seq($._value_head, repeat(choice($._token, $.declaration))),
    seq($._selector_head, repeat($._part)),
  ),
  rules: {
    // `color: red`。空白の無い `a:hover` は `pseudo` になる
    declaration: $ => prec(1, seq(field('name', $.identifier), ':')),
    // `=box($a)` と `+box(1px)`
    shorthand: $ => prec(1, seq(alias(choice('=', '+'), $.operator), field('name', $.name))),
    _shared: $ => choice(
      $.member, $.at_rule, $.flag, $.variable, $.placeholder, $.pseudo, $.parent, $.hole, $.address, $.keyword, $.constant,
      $.number, $.string_start, $.string_text, $.escape, $.string_end, $.interpolation_start, $.interpolation_end,
      $.block_comment, $.regex, '(', ')', '[', ']', '{', '}', ',', ';', ':', '.', '\\', $._other,
    ),
    _value_head: $ => choice(
      $.declaration, $.shorthand, $.definition, $.call, $.at_rule, $.flag, $.variable, $.hole, $.address, $.keyword,
      $.constant, $.number, $.string_start, $.string_text, $.escape, $.string_end, $.interpolation_start,
      $.interpolation_end, $.block_comment, $.regex, '(', ')', ']', '{', '}', ',', ';', ':', '\\', $._other,
    ),
    _selector_head: $ => choice(
      alias($.identifier, $.element), alias($.hash, $.id), $.member, $.pseudo, $.placeholder, $.parent, $.operator,
      alias(choice('=', '+'), $.operator), '.', '[',
    ),
    _part: $ => choice(alias($.identifier, $.element), alias($.hash, $.id), $.operator, $._shared, $.definition),
  },
});
