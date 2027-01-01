const flat = require('./flat.js');

module.exports = flat({
  name: 'flat_coffeescript',
  word: /([a-z_$]|[^\x00-\x7F])([A-Za-z0-9_$]|[^\x00-\x7F])*/,
  type: flat.UPPER,
  names: /([A-Za-z_$]|[^\x00-\x7F])([A-Za-z0-9_$]|[^\x00-\x7F])*/,
  keywords: flat.words(`
    and as async await break by case catch class continue debugger default delete do else export extends finally for from if
    import in instanceof is isnt loop new not of or own return super switch then throw try typeof unless until when while
    yield
  `),
  constants: flat.words('true false null undefined yes no on off NaN Infinity'),
  number: token(choice(
    /0[xX][0-9A-Fa-f]+n?/,
    /0[oO][0-7]+n?/,
    /0[bB][01]+n?/,
    /[0-9][0-9_]*(\.[0-9]+)?([eE][+-]?[0-9]+)?n?/,
  )),
  operators: token(choice(/[-+*=<>!&|^~?%]+/, '/', '/=', '//', '..', '...', '::')),
  comment: /#[^\n]*/,
  others: {
    self: token(choice('this', 'arguments')),
    // `a: 1` の名前
    key: /[A-Za-z_$][A-Za-z0-9_$]*:/,
    // `Foo::bar`
    prototype: /[A-Za-z_$][A-Za-z0-9_$]*::/,
    field: token(choice(/@[A-Za-z_$][A-Za-z0-9_$]*/, '@')),
  },
});
