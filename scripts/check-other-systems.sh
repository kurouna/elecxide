#!/bin/bash
# Windows の上で、Linux と macOS 向けの型と警告を確かめる。動かすことはできない。
# 初めに一度: rustup target add x86_64-unknown-linux-gnu aarch64-apple-darwin
#
# C と Metal は訳さない。その OS のコンパイラが要るが、型の確認には中身が要らないので、空のファイルで代える。
# 本物の組み立てと試験は、それぞれの OS で行う (.github/workflows/test.yml)。
cd "$(dirname "$0")/.." || exit 1
out=target/other-systems
mkdir -p $out
cat > $out/cc.rs <<'RS'
fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-o" {
            args.next().map_or(Ok(()), |file| std::fs::write(file, ""))?;
        } else if arg.ends_with(".a") {
            std::fs::write(arg, "!<arch>\n")?;
        }
    }
    Ok(())
}
RS
rustc $out/cc.rs -o $out/cc.exe || exit 1
cc=$(cygpath -m "$PWD/$out/cc.exe")

check() {
    local name=${1//-/_}
    # この PC に無い fontconfig を、組み立てるときには探させない
    env RUST_FONTCONFIG_DLOPEN=1 "CC_$name=$cc" "CXX_$name=$cc" "AR_$name=$cc" "RANLIB_$name=$cc" \
        cargo clippy --keep-going --workspace --all-targets --target "$1" -- -D warnings > "$out/$1.log" 2>&1
}

failed=0
for target in x86_64-unknown-linux-gnu aarch64-apple-darwin; do
    check $target
    ended=$?
    # 組み立ての途中で決まる場所に、シェーダーの代わりを置いて、もう一度
    missing=$(grep -oE '[^`]*shaders\.metallib' "$out/$target.log" | head -1 | tr '\\' '/')
    if [ -n "$missing" ]; then
        : > "$missing"
        check $target
        ended=$?
    fi
    if [ $ended -eq 0 ]; then
        echo "$target: ok"
    else
        grep -E "^error" -A6 "$out/$target.log" || tail -5 "$out/$target.log"
        failed=1
    fi
done
exit $failed
