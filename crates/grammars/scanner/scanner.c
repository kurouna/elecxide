// 正規表現では閉じられない、文字列と注釈を読む。
//
// 文字列の中の式には、また文字列を書ける。だから、開いている文字列を積んで覚える。
// 文法が平らで、どのトークンもいつでも現れてよいので、どれが来てよいか (`valid`) は見ない。

#include "scanner.h"

#include <string.h>

#include "tree_sitter/alloc.h"

// 並びは `languages/flat.js` の `externals` と同じ。
enum Kind {
    STRING_START,
    STRING_TEXT,
    ESCAPE,
    STRING_END,
    INTERPOLATION_START,
    INTERPOLATION_END,
    BROKEN_STRING,
    BLOCK_COMMENT,
    REGEX,
    PAREN_OPEN,
    PAREN_CLOSE,
    BRACE_OPEN,
    BRACE_CLOSE,
};

// 開いている文字列。
typedef struct {
    // 中の式で開いているかっこの数。0 なら、式ではなく文字の所にいる。
    uint16_t holes;
    // 開いたときの印。`#` の数か、名前をまとめた数。かっこの組なら、中で開いている数。
    uint16_t mark;
    // `Syntax` の何番目の規則か。
    uint16_t rule;
} String;

// これより深い入れ子は、ふつうの字として読む。
#define DEPTH_MAX 64

// 式の終わりを、これより先までは探さない。
#define LOOK_MAX 4096

typedef struct {
    uint32_t depth;
    String open[DEPTH_MAX];
} Scanner;

_Static_assert(sizeof(String) * DEPTH_MAX <= TREE_SITTER_SERIALIZATION_BUFFER_SIZE, "state must fit");

static bool is_line_end(const TSLexer *lexer) { return lexer->lookahead == '\n'; }

static bool is_blank(const TSLexer *lexer) {
    return lexer->lookahead == ' ' || lexer->lookahead == '\t' || lexer->lookahead == '\r';
}

static bool is_name(const TSLexer *lexer) {
    int32_t c = lexer->lookahead;
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_';
}

static bool is_hex(const TSLexer *lexer) {
    int32_t c = lexer->lookahead;
    return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
}

static void take(TSLexer *lexer) { lexer->advance(lexer, false); }

// ここまでをトークンにする。
static bool found(TSLexer *lexer, enum Kind kind) {
    lexer->mark_end(lexer);
    lexer->result_symbol = (TSSymbol)kind;
    return true;
}

// 前に `mark_end` した所までを、文字にする。
static bool found_text(TSLexer *lexer) {
    lexer->result_symbol = STRING_TEXT;
    return true;
}

// `word` が続いていれば進む。違えば、違う字の手前で止まる。
static bool takes(TSLexer *lexer, const char *word) {
    for (; *word; word++) {
        if (lexer->lookahead != *word) return false;
        take(lexer);
    }
    return true;
}

// `most` までの、続いている `#` の数。
static uint16_t hashes(TSLexer *lexer, uint16_t most) {
    uint16_t n = 0;
    while (n < most && lexer->lookahead == '#') {
        take(lexer);
        n++;
    }
    return n;
}

// 名前を 1 つの数にまとめる。名前が無ければ 0。
static uint16_t label(TSLexer *lexer) {
    uint32_t sum = 0;
    while (is_name(lexer)) {
        sum = (sum * 31 + (uint32_t)lexer->lookahead) % 65521 + 1;
        take(lexer);
    }
    return (uint16_t)sum;
}

// 式を囲むかっこの数。`{{` で始まる式は、`}}` で終わる。
static uint16_t hole_width(const Rule *rule) { return rule->hole[0] == rule->hole[1] ? 2 : 1; }

static bool scan_text(const Syntax *syntax, Scanner *scanner, TSLexer *lexer);

// 行の終わりで、書きかけのものを閉じる。後ろの行まで及ばないように、残すのは、行をまたげる外側の文字列だけ。
static bool scan_line_end(const Syntax *syntax, Scanner *scanner, TSLexer *lexer) {
    String *outer = &scanner->open[0];
    uint16_t flags = syntax->rules[outer->rule].flags;
    // F# の `$"…"` は行をまたげるが、中の式はまたげない
    bool is_kept = !(flags & ONE_LINE) && !(flags & BARE_HOLE && outer->holes > 0);
    scanner->depth = is_kept;
    outer->holes = 0;
    // ヒアドキュメントは改行から終わりを探すので、ここでは読まない
    if (is_kept) return scan_text(syntax, scanner, lexer);
    take(lexer);
    return found(lexer, BROKEN_STRING);
}

// 終わりの 1 字目を見ている。文字列がここで終わるか。
static bool closes(const Rule *rule, const String *string, TSLexer *lexer) {
    if (rule->flags & HEREDOC) {
        take(lexer);
        while (is_blank(lexer)) take(lexer);
        return label(lexer) == string->mark && !is_name(lexer);
    }
    if (rule->flags & LABELED) {
        return takes(lexer, "|") && label(lexer) == string->mark && takes(lexer, rule->close);
    }
    if (!takes(lexer, rule->close)) return false;
    return !(rule->flags & HASHES) || hashes(lexer, string->mark) == string->mark;
}

// `\` の後。`\n`、`\x41`、`\u0041`、`\u{1F600}`。
static bool scan_escape(const Rule *rule, TSLexer *lexer) {
    int digits = lexer->lookahead == 'u' ? 4 : lexer->lookahead == 'x' ? 2 : 0;
    // `\` で行を続けられる。Swift では続けられず、ヒアドキュメントは改行から終わりを探す
    if (!lexer->eof(lexer) && !(is_line_end(lexer) && rule->flags & (HASHES | HEREDOC))) take(lexer);
    found(lexer, ESCAPE);
    if (digits > 0 && lexer->lookahead == '{') {
        take(lexer);
        for (int n = 0; n < 8 && is_hex(lexer); n++) take(lexer);
        return takes(lexer, "}") ? found(lexer, ESCAPE) : true;
    }
    while (digits-- > 0 && is_hex(lexer)) take(lexer);
    return found(lexer, ESCAPE);
}

// 式が、この行で閉じるか。見るだけで、トークンには入れない。
static bool closes_in_line(const Rule *rule, TSLexer *lexer) {
    char opens = rule->hole[strlen(rule->hole) - 1], closes = opens == '(' ? ')' : '}';
    uint32_t depth = hole_width(rule);
    for (int n = 0; n < LOOK_MAX && !lexer->eof(lexer) && !is_line_end(lexer); n++) {
        if (lexer->lookahead == opens) depth++;
        if (lexer->lookahead == closes && --depth == 0) return true;
        take(lexer);
    }
    return false;
}

// 式の始まりの 1 字目を見ている。式か、`%{名前}` ならその全部をトークンにする。
static bool scan_hole(const Rule *rule, String *string, TSLexer *lexer) {
    if (rule->flags & NAME_HOLE) {
        while (!lexer->eof(lexer) && !is_line_end(lexer) && lexer->lookahead != '}') {
            if (lexer->lookahead == rule->close[0]) return found(lexer, ESCAPE);
            take(lexer);
        }
        takes(lexer, "}");
        return found(lexer, ESCAPE);
    }
    found(lexer, INTERPOLATION_START);
    // 書きかけの式を式と認めると、文字列の終わりの記号まで、式の中のものとして読んでしまう
    if (!(rule->flags & (ONE_LINE | BARE_HOLE)) && !closes_in_line(rule, lexer)) {
        lexer->result_symbol = ESCAPE;
        return true;
    }
    string->holes = hole_width(rule);
    return true;
}

// 文字列の、文字の所。
static bool scan_text(const Syntax *syntax, Scanner *scanner, TSLexer *lexer) {
    String *string = &scanner->open[scanner->depth - 1];
    const Rule *rule = &syntax->rules[string->rule];
    char first = rule->flags & HEREDOC ? '\n' : rule->flags & LABELED ? '|' : rule->close[0];
    const char *hole = rule->hole;
    bool is_one_line = rule->flags & ONE_LINE || scanner->depth > 1;
    char opens = rule->flags & PAIRED ? rule->open[strlen(rule->open) - 1] : 0;
    for (bool has_text = false;; has_text = true) {
        // 何かを見つけたら、その前までが文字
        lexer->mark_end(lexer);
        if (lexer->eof(lexer)) return has_text && found_text(lexer);
        if (is_line_end(lexer) && is_one_line) {
            return has_text ? found_text(lexer) : scan_line_end(syntax, scanner, lexer);
        }
        if (lexer->lookahead == first) {
            if (!closes(rule, string, lexer)) continue;
            if (rule->flags & DOUBLED_CLOSE && lexer->lookahead == first) {
                take(lexer);
                continue;
            }
            if (rule->flags & PAIRED && string->mark > 0) {
                string->mark--;
                continue;
            }
            while (rule->flags & LONG_CLOSE && lexer->lookahead == first) take(lexer);
            if (has_text) return found_text(lexer);
            scanner->depth--;
            return found(lexer, STRING_END);
        }
        if (opens && lexer->lookahead == opens) {
            take(lexer);
            string->mark++;
            continue;
        }
        if (rule->escape && lexer->lookahead == rule->escape) {
            take(lexer);
            if (rule->flags & HASHES && hashes(lexer, string->mark) != string->mark) continue;
            if (has_text) return found_text(lexer);
            if (!hole || hole[0] != rule->escape || lexer->lookahead != hole[1]) return scan_escape(rule, lexer);
            take(lexer);
            return scan_hole(rule, string, lexer);
        }
        if (hole && lexer->lookahead == hole[0]) {
            if (!takes(lexer, hole)) continue;
            if (rule->flags & DOUBLED_HOLE && lexer->lookahead == hole[0]) {
                take(lexer);
                continue;
            }
            return has_text ? found_text(lexer) : scan_hole(rule, string, lexer);
        }
        take(lexer);
    }
}

// `open` に 1 字を足すと、始まりではなくなるか。
static bool is_plain(const Syntax *syntax, const char *open, const TSLexer *lexer) {
    size_t len = strlen(open);
    for (uint32_t i = 0; i < syntax->count; i++) {
        const Rule *rule = &syntax->rules[i];
        if (rule->flags & PLAIN && !strncmp(rule->open, open, len) && rule->open[len] == lexer->lookahead) return true;
    }
    return false;
}

// 始まりの記号は読んだ。終わりまで、または本文の終わりまで。
static bool scan_comment(const Syntax *syntax, const Rule *rule, TSLexer *lexer) {
    lexer->result_symbol = BLOCK_COMMENT;
    // `before` は、文字列が始まる前の `depth`
    uint32_t depth = 1, before = 0;
    bool is_in_string = false;
    while (!lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;
        if (c == '"' && rule->flags & QUOTED) {
            take(lexer);
            if (is_in_string) depth = before;
            before = depth;
            is_in_string = !is_in_string;
        } else if (is_line_end(lexer)) {
            // その行で閉じなければ、文字列ではない。中で見つけた終わりが、本当の終わり
            if (depth == 0) return true;
            is_in_string = false;
            take(lexer);
        } else if (depth > 0 && c == rule->close[0]) {
            if (!takes(lexer, rule->close) || --depth > 0) continue;
            lexer->mark_end(lexer);
            if (!is_in_string) return true;
        } else if (depth > 0 && rule->flags & NESTED && c == rule->open[0]) {
            if (takes(lexer, rule->open) && !is_plain(syntax, rule->open, lexer)) depth++;
        } else {
            take(lexer);
        }
    }
    if (depth > 0) lexer->mark_end(lexer);
    return true;
}

// 始まりの記号は読んだ。行の頭で始まったのでなければ、その行で終わる。`indent` は、すぐ前の空白の数。
static bool scan_indented_comment(const Rule *rule, TSLexer *lexer, uint32_t indent) {
    lexer->result_symbol = BLOCK_COMMENT;
    uint32_t column = indent + (uint32_t)strlen(rule->open);
    while (!lexer->eof(lexer) && !is_line_end(lexer)) {
        if (rule->close[0] && lexer->lookahead == rule->close[0]) {
            take(lexer);
            column++;
            if (lexer->lookahead != rule->close[1]) continue;
            take(lexer);
            lexer->mark_end(lexer);
            return true;
        }
        take(lexer);
        column++;
    }
    lexer->mark_end(lexer);
    // 列を尋ねると、行の頭から数え直されることがある。1 行に 1 度で済むよう、行の終わりで尋ねる
    bool is_first = is_line_end(lexer) && lexer->get_column(lexer) == column;
    while (is_first && is_line_end(lexer)) {
        take(lexer);
        uint32_t width = 0;
        for (; is_blank(lexer); width++) take(lexer);
        // 空の行は、後ろに続きがあるときだけ、注釈に入る
        if (is_line_end(lexer)) continue;
        if (lexer->eof(lexer) || width <= indent) break;
        while (!lexer->eof(lexer) && !is_line_end(lexer)) take(lexer);
        lexer->mark_end(lexer);
    }
    return true;
}

// `/` は読んだ。割り算と紛らわしいので、空白の後にあり、後ろに空白が無く、その行で閉じるものだけを正規表現とする。
//
// `is_regex_strict` なら、空白の後でなくても、閉じた後ろが割り算ではありえない字なら正規表現とする (`f(/a/)`)。
static bool scan_regex(const Syntax *syntax, TSLexer *lexer, bool is_after_blank) {
    if (is_blank(lexer) || lexer->lookahead == '=' || lexer->lookahead == '/') return false;
    int32_t depth = 0, braces = 0;
    bool ends_blank = false;
    for (bool is_in_class = false; is_in_class || lexer->lookahead != '/'; take(lexer)) {
        ends_blank = is_blank(lexer);
        bool is_escaped = lexer->lookahead == '\\';
        if (is_escaped) take(lexer);
        if (lexer->eof(lexer) || is_line_end(lexer)) return false;
        if (!is_escaped && lexer->lookahead == '[') is_in_class = true;
        if (!is_escaped && lexer->lookahead == ']') is_in_class = false;
        if (!is_escaped && !is_in_class && lexer->lookahead == '(') depth++;
        if (!is_escaped && !is_in_class && lexer->lookahead == ')' && --depth < 0 && syntax->is_regex_strict) return false;
        // `func /(a: A) { a.x/2 }` の本体を、飲み込まない
        if (!is_escaped && !is_in_class) braces += (lexer->lookahead == '{') - (lexer->lookahead == '}');
    }
    if (syntax->is_regex_strict && (ends_blank || depth != 0 || braces != 0)) return false;
    take(lexer);
    // Swift には、後ろに付ける字が無い
    while (!syntax->is_regex_strict && is_name(lexer)) take(lexer);
    if (!is_after_blank && lexer->lookahead != ')' && lexer->lookahead != ',' && lexer->lookahead != ']') return false;
    return found(lexer, REGEX);
}

// `#/…/#` の `/` から。割り算と紛れない。閉じる側の `#` の数は、開く側と同じ。
// すぐに改行すれば、何行でも続く。
static bool scan_marked_regex(TSLexer *lexer, uint16_t mark) {
    take(lexer);
    bool is_long = is_line_end(lexer);
    while (!lexer->eof(lexer) && (is_long || !is_line_end(lexer))) {
        if (lexer->lookahead == '\\') {
            take(lexer);
            if (!is_long && is_line_end(lexer)) return false;
        } else if (lexer->lookahead == '/') {
            take(lexer);
            if (hashes(lexer, mark) == mark) return found(lexer, REGEX);
            continue;
        }
        take(lexer);
    }
    return false;
}

static bool open_string(Scanner *scanner, TSLexer *lexer, uint16_t rule, uint16_t mark) {
    if (scanner->depth == DEPTH_MAX) return false;
    scanner->open[scanner->depth++] = (String){.holes = 0, .mark = mark, .rule = rule};
    lexer->result_symbol = STRING_START;
    return true;
}

// 文字列か注釈か正規表現の始まり。記号は、いちばん長く当てはまるものを選ぶ。
//
// `blanks` は、すぐ前に読み飛ばした空白の数。
static bool scan_start(const Syntax *syntax, Scanner *scanner, TSLexer *lexer, uint32_t blanks) {
    bool is_after_blank = blanks > 0;
    bool is_slash = lexer->lookahead == '/';
    uint16_t mark = syntax->has_hashes ? hashes(lexer, UINT8_MAX) : 0;
    if (mark > 0 && syntax->has_regex && lexer->lookahead == '/') return scan_marked_regex(lexer, mark);
    // まだ当てはまりうる規則を、1 ビットずつで持つ
    uint32_t live = (uint32_t)((1ull << syntax->count) - 1), len = 0;
    int best = -1;
    for (;; len++) {
        uint32_t next = 0;
        for (uint32_t i = 0; i < syntax->count; i++) {
            if (live >> i & 1 && syntax->rules[i].open[len] == lexer->lookahead) next |= 1u << i;
        }
        // 本文の終わりは 0 で、`open` の終わりと同じ
        if (next == 0 || lexer->eof(lexer)) break;
        live = next;
        take(lexer);
        for (uint32_t i = 0; i < syntax->count; i++) {
            if (!(live >> i & 1) || syntax->rules[i].open[len + 1] != '\0') continue;
            best = (int)i;
            live &= ~(1u << i);
            lexer->mark_end(lexer);
        }
    }
    if (best < 0) {
        if (!is_slash || !syntax->has_regex || len > 1) return false;
        if (!is_after_blank && !syntax->is_regex_strict) return false;
        if (len == 0) take(lexer);
        return scan_regex(syntax, lexer, is_after_blank);
    }
    const Rule *rule = &syntax->rules[best];
    if (rule->flags & PLAIN || (mark > 0 && !(rule->flags & HASHES))) return false;
    if (rule->flags & INDENTED) return scan_indented_comment(rule, lexer, blanks);
    if (rule->flags & COMMENT) return scan_comment(syntax, rule, lexer);
    if (rule->flags & (LABELED | HEREDOC)) {
        // `{%sql id|…|id}`
        if (rule->flags & LABELED && lexer->lookahead == '%') {
            while (lexer->lookahead == '%' || lexer->lookahead == '.' || is_name(lexer)) take(lexer);
            while (is_blank(lexer)) take(lexer);
        }
        mark = label(lexer);
        if (rule->flags & HEREDOC ? mark == 0 : !takes(lexer, "|")) return false;
        lexer->mark_end(lexer);
    }
    return open_string(scanner, lexer, (uint16_t)best, mark);
}

// 文字列の外か、文字列の中の式。
static bool scan_code(const Syntax *syntax, Scanner *scanner, TSLexer *lexer) {
    uint32_t blanks = 0;
    for (; is_blank(lexer); blanks++) lexer->advance(lexer, true);
    if (scanner->depth == 0) return scan_start(syntax, scanner, lexer, blanks);
    String *string = &scanner->open[scanner->depth - 1];
    const Rule *rule = &syntax->rules[string->rule];
    if (is_line_end(lexer)) return scan_line_end(syntax, scanner, lexer);
    if (rule->flags & BARE_HOLE && lexer->lookahead == rule->close[0]) {
        string->holes = 0;
        return scan_text(syntax, scanner, lexer);
    }
    if (rule->flags & FORMATS && lexer->lookahead == ':' && string->holes == hole_width(rule)) {
        take(lexer);
        if (lexer->lookahead == ':') return false;
        while (!lexer->eof(lexer) && !is_line_end(lexer) && lexer->lookahead != '}' && lexer->lookahead != '"') {
            take(lexer);
        }
        return found(lexer, ESCAPE);
    }
    // 式の終わりを知るため、式を囲むのと同じかっこを数える
    bool is_paren = rule->hole[strlen(rule->hole) - 1] == '(';
    if (lexer->lookahead == (is_paren ? '(' : '{') && string->holes < UINT16_MAX) {
        string->holes++;
        take(lexer);
        return found(lexer, is_paren ? PAREN_OPEN : BRACE_OPEN);
    }
    if (lexer->lookahead == (is_paren ? ')' : '}')) {
        string->holes--;
        take(lexer);
        return found(lexer, string->holes == 0 ? INTERPOLATION_END : is_paren ? PAREN_CLOSE : BRACE_CLOSE);
    }
    return scan_start(syntax, scanner, lexer, blanks);
}

void *flat_create(void) { return ts_calloc(1, sizeof(Scanner)); }

void flat_destroy(void *payload) { ts_free(payload); }

unsigned flat_serialize(const void *payload, char *buffer) {
    const Scanner *scanner = payload;
    unsigned size = scanner->depth * (unsigned)sizeof(String);
    memcpy(buffer, scanner->open, size);
    return size;
}

void flat_deserialize(void *payload, const char *buffer, unsigned length) {
    Scanner *scanner = payload;
    scanner->depth = length / (unsigned)sizeof(String);
    if (length > 0) memcpy(scanner->open, buffer, length);
}

bool flat_scan(const Syntax *syntax, void *payload, TSLexer *lexer) {
    Scanner *scanner = payload;
    bool is_in_text = scanner->depth > 0 && scanner->open[scanner->depth - 1].holes == 0;
    return is_in_text ? scan_text(syntax, scanner, lexer) : scan_code(syntax, scanner, lexer);
}
