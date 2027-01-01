const flat = require('./flat.js');

module.exports = flat({
  name: 'flat_fsharp',
  word: token(choice(/([a-z_]|[^\x00-\x7F])([A-Za-z0-9_']|[^\x00-\x7F])*/, /``[^`\n]+``/)),
  type: /[A-Z]([A-Za-z0-9_']|[^\x00-\x7F])*/,
  // `.Length` も `.map` も、型ではなくその中の名前
  names: flat.ANY,
  keywords: flat.words(`
    abstract and as assert base begin class default delegate do do! done downcast downto elif else end exception extern
    finally fixed for fun function global if in inherit inline interface internal lazy let let! match match! member module
    mutable namespace new not of open or override private public rec return return! select sig static struct then to
    try type upcast use use! val void when while with yield yield!
  `),
  constants: ['true', 'false', 'null'],
  number: token(choice(
    /0[xX][0-9A-Fa-f][0-9A-Fa-f_]*(uy|us|ul|UL|un|[ysulLn])?/,
    /0[oO][0-7][0-7_]*(uy|us|ul|UL|un|[ysulLn])?/,
    /0[bB][01][01_]*(uy|us|ul|UL|un|[ysulLn])?/,
    /[0-9][0-9_]*(\.[0-9][0-9_]*)?([eE][+-]?[0-9][0-9_]*)?(uy|us|ul|UL|un|[ysulLnfFmMINGZ])?/,
  )),
  // `[|@"…"|]` の `@` は文字列の始まりなので、ほかの記号とつなげない
  operators: token(choice(/[-+*=<>!&|^~?%]+/, '$', '@', '/', '/=', '..', '::', ':=', ':>', ':?', ':?>')),
  comment: /\/\/[^\n]*/,
  others: {
    builtin_type: choice(...flat.words(`
      bool byte char decimal double exn float float32 int int16 int32 int64 list nativeint obj option sbyte seq single
      string uint16 uint32 uint64 unativeint unit
    `)),
    character: /'([^'\\\n]|\\[^\n][0-9A-Fa-f]*)'B?/,
    type_parameter: /'[A-Za-z_][A-Za-z0-9_]*/,
    attribute: /\[<[^\n>]*(>[^\n\]>]+)*>\]/,
    directive: /#[A-Za-z]+/,
  },
});
