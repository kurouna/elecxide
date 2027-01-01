const flat = require('./flat.js');

module.exports = flat({
  name: 'flat_swift',
  word: token(choice(
    flat.LOWER,
    // `class` のように、予約語を名前にするとき
    /`[^`\n]+`/,
    /\$[A-Za-z0-9_]+/,
  )),
  type: flat.UPPER,
  names: flat.LOWER,
  definers: ['func', 'macro'],
  namesKeywords: true,
  namesOperators: true,
  keywords: flat.words(`
    actor associatedtype case class deinit enum extension func import init let macro operator precedencegroup protocol
    struct subscript typealias var
    async borrowing consuming convenience distributed dynamic fileprivate final indirect infix inout internal isolated
    lazy mutating nonisolated nonmutating open optional override package postfix prefix private public required rethrows
    static throws unowned weak didSet get set willSet
    any as await break catch continue default defer do else fallthrough for guard if in is repeat return some switch
    throw try where while
  `),
  constants: ['true', 'false', 'nil'],
  number: token(choice(
    /0x[0-9A-Fa-f][0-9A-Fa-f_]*(\.[0-9A-Fa-f][0-9A-Fa-f_]*)?([pP][+-]?[0-9][0-9_]*)?/,
    /0o[0-7][0-7_]*/,
    /0b[01][01_]*/,
    /[0-9][0-9_]*(\.[0-9][0-9_]*)?([eE][+-]?[0-9][0-9_]*)?/,
  )),
  // `a*/* 注釈 */` を読み違えないよう、`/` はほかの記号とつなげない
  operators: token(choice(/[-+*=<>!&|^~?%]+/, '/', '/=', '...', '..<')),
  comment: /\/\/[^\n]*/,
  others: {
    self: choice('self', 'super'),
    attribute: /@[A-Za-z_][A-Za-z0-9_]*/,
    directive: /#[A-Za-z_][A-Za-z0-9_]*/,
  },
});
