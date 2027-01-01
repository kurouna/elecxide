// 文字列と注釈の、言語ごとの規則。

#ifndef ELECXIDE_SCANNER_H
#define ELECXIDE_SCANNER_H

#include "tree_sitter/parser.h"

enum Flags {
    // 行の終わりまでに閉じる。閉じ忘れても、その行だけで済む。
    ONE_LINE = 1 << 0,
    // 終わりの記号を 2 つ並べると、ただの字。
    DOUBLED_CLOSE = 1 << 1,
    // `{{` は、式の始まりではなく、ただの字。
    DOUBLED_HOLE = 1 << 2,
    // `#"…"#` のように、同じ数の `#` で囲める。`\` の後にも、その数の `#` が要る。
    HASHES = 1 << 3,
    // `{id|…|id}` のように、名前で囲む。
    LABELED = 1 << 4,
    // `<<-ID` から、行の頭の `ID` まで。
    HEREDOC = 1 << 5,
    // 中に同じかっこの組を書ける。
    PAIRED = 1 << 6,
    // 終わりの記号より多く続く引用符は、中の字。
    LONG_CLOSE = 1 << 7,
    // 式の中に、終わりの記号は書けない。
    BARE_HOLE = 1 << 8,
    // 式の後に `:` で、書き方を添えられる。
    FORMATS = 1 << 9,
    // 式ではなく、`}` までの名前。
    NAME_HOLE = 1 << 10,
    COMMENT = 1 << 11,
    // 注釈の中に注釈を書ける。
    NESTED = 1 << 12,
    // 注釈の中でも、閉じた文字列の中の記号は数えない。
    QUOTED = 1 << 13,
    // 似ているが、始まりではないもの。
    PLAIN = 1 << 14,
    // 行の頭で始まる注釈は、それより深く字下げした行が続く間、終わりの記号が無くても続く。
    INDENTED = 1 << 15,
};

typedef struct {
    const char *open;
    const char *close;
    // 中の式の始まり。最後の字が、式を囲むかっこ。無ければ NULL。
    const char *hole;
    // 次の字を、ただの字にする字。無ければ 0。
    char escape;
    uint16_t flags;
} Rule;

typedef struct {
    const Rule *rules;
    // 32 まで。
    uint32_t count;
    bool has_regex;
    // 正規表現は空白で終わらず、かっこが釣り合う。そうでない `/` は演算子
    bool is_regex_strict;
    bool has_hashes;
} Syntax;

void *flat_create(void);
void flat_destroy(void *payload);
unsigned flat_serialize(const void *payload, char *buffer);
void flat_deserialize(void *payload, const char *buffer, unsigned length);
bool flat_scan(const Syntax *syntax, void *payload, TSLexer *lexer);

#endif
