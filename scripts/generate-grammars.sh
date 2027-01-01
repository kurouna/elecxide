#!/usr/bin/env bash
# 自作の文法 (crates/grammars/languages) から、組み込む C を作り直す。
#
# 使い方: TREE_SITTER=<tree-sitter の道具> bash scripts/generate-grammars.sh
# 道具は https://github.com/tree-sitter/tree-sitter/releases にある。版は 0.27.3 で作っている。
set -euo pipefail
cd "$(dirname "$0")/../crates/grammars"
made=$(mktemp -d)
trap 'rm -rf "$made"' EXIT
mkdir -p parsers include/tree_sitter
for grammar in languages/*.js; do
    name=$(basename "$grammar" .js)
    [ "$name" = flat ] && continue
    "${TREE_SITTER:-tree-sitter}" generate --js-runtime native --output "$made/$name" "$grammar"
    cp "$made/$name/parser.c" "parsers/$name.c"
    cp "$made/$name/tree_sitter/"{alloc,parser}.h include/tree_sitter/
done
# 作り直し忘れに、試験が気付けるように
cksum languages/*.js > parsers/SOURCES
wc -c parsers/*.c
