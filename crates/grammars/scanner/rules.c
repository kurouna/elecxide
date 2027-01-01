// 言語ごとの、文字列と注釈の書き方。

#include "scanner.h"

// 生成した `parsers/<言語>.c` が呼ぶ、決まった名前の関数を作る。
#define SCANNER(language, ...)                                                                                \
    void *tree_sitter_flat_##language##_external_scanner_create(void) { return flat_create(); }               \
    void tree_sitter_flat_##language##_external_scanner_destroy(void *payload) { flat_destroy(payload); }     \
    unsigned tree_sitter_flat_##language##_external_scanner_serialize(void *payload, char *buffer) {          \
        return flat_serialize(payload, buffer);                                                               \
    }                                                                                                         \
    void tree_sitter_flat_##language##_external_scanner_deserialize(void *payload, const char *buffer,        \
                                                                    unsigned length) {                        \
        flat_deserialize(payload, buffer, length);                                                            \
    }                                                                                                         \
    bool tree_sitter_flat_##language##_external_scanner_scan(void *payload, TSLexer *lexer,                   \
                                                             const bool *valid) {                             \
        static const Syntax syntax = {language, sizeof(language) / sizeof(Rule), __VA_ARGS__};                \
        _Static_assert(sizeof(language) / sizeof(Rule) < 32, "one bit for each rule");                        \
        (void)valid;                                                                                          \
        return flat_scan(&syntax, payload, lexer);                                                            \
    }

static const Rule swift[] = {
    {"\"", "\"", "\\(", '\\', HASHES | ONE_LINE},
    {"\"\"\"", "\"\"\"", "\\(", '\\', HASHES},
    {"/*", "*/", NULL, 0, COMMENT | NESTED},
};
SCANNER(swift, .has_hashes = true, .has_regex = true, .is_regex_strict = true)

static const Rule verilog[] = {
    {"\"", "\"", NULL, '\\', ONE_LINE},
    {"/*", "*/", NULL, 0, COMMENT},
};
SCANNER(verilog, 0)

static const Rule fsharp[] = {
    {"\"", "\"", NULL, '\\', 0},
    {"\"\"\"", "\"\"\"", NULL, 0, 0},
    {"@\"", "\"", NULL, 0, DOUBLED_CLOSE},
    {"$\"", "\"", "{", '\\', DOUBLED_HOLE | BARE_HOLE | FORMATS},
    {"$@\"", "\"", "{", 0, DOUBLED_CLOSE | DOUBLED_HOLE | BARE_HOLE | FORMATS},
    {"@$\"", "\"", "{", 0, DOUBLED_CLOSE | DOUBLED_HOLE | BARE_HOLE | FORMATS},
    {"$\"\"\"", "\"\"\"", "{", 0, DOUBLED_HOLE | FORMATS},
    {"$$\"\"\"", "\"\"\"", "{{", 0, FORMATS},
    {"(*", "*)", NULL, 0, COMMENT | NESTED | QUOTED},
    // 掛け算の関数
    {"(*)", "", NULL, 0, PLAIN},
};
SCANNER(fsharp, 0)

static const Rule ocaml[] = {
    {"\"", "\"", NULL, '\\', 0},
    {"{", "}", NULL, 0, LABELED},
    {"(*", "*)", NULL, 0, COMMENT | NESTED | QUOTED},
};
SCANNER(ocaml, 0)

// 1 行の文字列は、規則のうえでは行をまたげる。正規表現の中の `"` を始まりと読み違えたときに、後ろの全部が文字列に
// なるよりは、行で閉じるほうがよい。
static const Rule crystal[] = {
    {"\"", "\"", "#{", '\\', ONE_LINE},
    {"`", "`", "#{", '\\', ONE_LINE},
    {"%(", ")", "#{", '\\', PAIRED},
    {"%[", "]", "#{", '\\', PAIRED},
    {"%{", "}", "#{", '\\', PAIRED},
    {"%Q(", ")", "#{", '\\', PAIRED},
    {"%Q[", "]", "#{", '\\', PAIRED},
    {"%q(", ")", NULL, 0, PAIRED},
    {"%q[", "]", NULL, 0, PAIRED},
    {"%w(", ")", NULL, 0, PAIRED},
    {"%w[", "]", NULL, 0, PAIRED},
    {"%w{", "}", NULL, 0, PAIRED},
    {"%w<", ">", NULL, 0, PAIRED},
    {"%i(", ")", NULL, 0, PAIRED},
    {"%i[", "]", NULL, 0, PAIRED},
    {"%i{", "}", NULL, 0, PAIRED},
    {"%r(", ")", "#{", '\\', PAIRED},
    {"%r[", "]", "#{", '\\', PAIRED},
    {"%r{", "}", "#{", '\\', PAIRED},
    {"%x(", ")", "#{", '\\', PAIRED},
    {"%w|", "|", NULL, 0, 0},
    {"%r|", "|", "#{", '\\', 0},
    {"<<-", "", "#{", '\\', HEREDOC},
    {"<<-'", "", NULL, 0, HEREDOC},
};
SCANNER(crystal, .has_regex = true)

static const Rule nim[] = {
    {"\"", "\"", NULL, '\\', ONE_LINE},
    {"\"\"\"", "\"\"\"", NULL, 0, LONG_CLOSE},
    {"r\"", "\"", NULL, 0, DOUBLED_CLOSE | ONE_LINE},
    {"r\"\"\"", "\"\"\"", NULL, 0, LONG_CLOSE},
    {"&\"", "\"", "{", '\\', DOUBLED_HOLE | BARE_HOLE | FORMATS | ONE_LINE},
    {"&\"\"\"", "\"\"\"", "{", 0, DOUBLED_HOLE | FORMATS | LONG_CLOSE},
    {"fmt\"", "\"", "{", 0, DOUBLED_CLOSE | DOUBLED_HOLE | BARE_HOLE | FORMATS | ONE_LINE},
    {"fmt\"\"\"", "\"\"\"", "{", 0, DOUBLED_HOLE | FORMATS | LONG_CLOSE},
    {"#[", "]#", NULL, 0, COMMENT | NESTED},
    {"##[", "]##", NULL, 0, COMMENT | NESTED},
};
SCANNER(nim, 0)

// `"…"` を行で閉じる理由は、Crystal と同じ。
static const Rule coffeescript[] = {
    {"\"", "\"", "#{", '\\', ONE_LINE},
    {"'", "'", NULL, '\\', ONE_LINE},
    {"\"\"\"", "\"\"\"", "#{", '\\', 0},
    {"'''", "'''", NULL, '\\', 0},
    {"`", "`", NULL, '\\', ONE_LINE},
    {"```", "```", NULL, '\\', 0},
    {"///", "///", "#{", '\\', 0},
    {"###", "###", NULL, 0, COMMENT},
    // 飾りの線
    {"####", "", NULL, 0, PLAIN},
};
SCANNER(coffeescript, .has_regex = true)

static const Rule apache[] = {
    {"\"", "\"", "%{", '\\', NAME_HOLE | ONE_LINE},
    {"'", "'", "%{", '\\', NAME_HOLE | ONE_LINE},
};
SCANNER(apache, 0)

static const Rule sass[] = {
    {"\"", "\"", "#{", '\\', ONE_LINE},
    {"'", "'", "#{", '\\', ONE_LINE},
    {"//", "", NULL, 0, COMMENT | INDENTED},
    {"/*", "*/", NULL, 0, COMMENT | INDENTED},
};
SCANNER(sass, 0)
