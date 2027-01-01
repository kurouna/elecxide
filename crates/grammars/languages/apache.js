const flat = require('./flat.js');

module.exports = flat({
  name: 'flat_apache',
  word: /[A-Za-z][A-Za-z0-9_]*/,
  hasCalls: false,
  first: 'command',
  keywords: flat.words('from env expr valid-user user group host ip'),
  constants: flat.words('On Off on off All None all none granted denied Deny Allow deny allow always set unset append add'),
  number: /[0-9]+/,
  operators: token(choice('!', '<', '>')),
  comment: /#[^\n]*/,
  others: {
    section: /<\/?[A-Za-z]+/,
    variable: token(choice(/%\{[^}\s]*\}/, /\$\{[^}\s]*\}/, /[$%][0-9]/)),
    flags: /\[[A-Z][A-Za-z]*(=[^\],\s]*)?(,[A-Za-z]+(=[^\],\s]*)?)*\]/,
    // パスや正規表現
    value: /[^\s"'<>%$]+/,
  },
});
