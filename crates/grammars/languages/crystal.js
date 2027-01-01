const flat = require('./flat.js');

module.exports = flat({
  name: 'flat_crystal',
  word: /([a-z_]|[^\x00-\x7F])([A-Za-z0-9_]|[^\x00-\x7F])*[?!]?/,
  type: flat.UPPER,
  names: /([a-z_]|[^\x00-\x7F])([A-Za-z0-9_]|[^\x00-\x7F])*[?!]?/,
  definers: ['def', 'macro', 'fun'],
  // `def self.create`
  skips: $ => [prec.right(1, seq(alias('self', $.self), optional(seq('.', optional(field('name', $.name))))))],
  namesKeywords: true,
  namesOperators: true,
  keywords: flat.words(`
    abstract alias annotation as as? asm begin break case class def do else elsif end ensure enum extend for forall fun if
    in include instance_sizeof is_a? lib macro module next nil? of offsetof out pointerof private protected require rescue
    responds_to? return select sizeof struct super then type typeof uninitialized union unless until verbatim when while
    with yield getter setter property
  `),
  constants: ['true', 'false', 'nil'],
  number: token(choice(
    /0x[0-9A-Fa-f][0-9A-Fa-f_]*([iu](8|16|32|64|128))?/,
    /0o[0-7][0-7_]*([iu](8|16|32|64|128))?/,
    /0b[01][01_]*([iu](8|16|32|64|128))?/,
    /[0-9][0-9_]*(\.[0-9][0-9_]*)?([eE][+-]?[0-9][0-9_]*)?([iu](8|16|32|64|128)|f(32|64))?/,
  )),
  operators: token(choice(/[-+*=<>!&|^~?%]+/, '/', '/=', '//', '..', '...', '::')),
  comment: /#[^\n]*/,
  others: {
    self: 'self',
    character: /'([^'\\\n]|\\[^\n]([0-9A-Fa-f]*|\{[0-9A-Fa-f]+\}))'/,
    symbol: token(choice(/:[A-Za-z_][A-Za-z0-9_]*[?!]?/, /:"[^"\n]*"/)),
    // `{name: 1}` の名前
    key: /[A-Za-z_][A-Za-z0-9_]*:[ ]/,
    attribute: /@\[[A-Z][A-Za-z0-9_:]*/,
    field: /@@?[a-z_][A-Za-z0-9_]*/,
    // `{{ x }}` と `{% if %}` の端
    directive: token(choice('{%', '%}')),
  },
});
