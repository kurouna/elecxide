const flat = require('./flat.js');

module.exports = flat({
  name: 'flat_nim',
  word: token(choice(flat.LOWER, /`[^`\n]+`/)),
  type: flat.UPPER,
  names: flat.LOWER,
  definers: ['proc', 'func', 'method', 'iterator', 'converter', 'macro', 'template'],
  namesOperators: true,
  keywords: flat.words(`
    addr and as asm bind block break case cast concept const continue converter defer discard distinct div do elif else
    end enum except export finally for from func if import in include interface is isnot iterator let macro method mixin
    mod not notin object of or out proc ptr raise ref return shl shr static template try tuple type using var when while
    xor yield
  `),
  constants: ['true', 'false', 'nil'],
  number: token(choice(
    /0[xX][0-9A-Fa-f][0-9A-Fa-f_]*('?[iuf](8|16|32|64)|'u)?/,
    /0[oc][0-7][0-7_]*('?[iu](8|16|32|64)?)?/,
    /0[bB][01][01_]*('?[iu](8|16|32|64)?)?/,
    /[0-9][0-9_]*(\.[0-9][0-9_]*)?([eE][+-]?[0-9][0-9_]*)?('?[iuf](8|16|32|64)|'?[ufd]|'[a-z]+)?/,
  )),
  operators: token(choice(/[-+*=<>!&|^~?%$@]+/, '/', '/=', '..', '..<', '..^')),
  comment: /#[^\n]*/,
  others: {
    builtin_type: choice(...flat.words(`
      array auto bool byte char cint cstring float float32 float64 int int8 int16 int32 int64 openArray pointer range seq
      set string typed uint uint8 uint16 uint32 uint64 untyped varargs void
    `)),
    result: 'result',
    character: /'([^'\\\n]|\\[^'\n][0-9A-Fa-f]*|\\')'/,
    pragma: token(choice('{.', '.}')),
  },
});
