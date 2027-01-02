//! 実行ファイルに、アイコンと版の情報を入れる。Windows だけが読む。
//!
//! 入れるのは 2 つだけなので、資源の道具 (`rc.exe`) は使わず、その出力 (`.res`) をここで書く。

use std::env;
use std::fs;
use std::path::Path;

const ICON: &str = "../../assets/icons/elecxide.ico";
/// 資源の種類の番号。
const ICON_IMAGE: u16 = 3;
const ICON_GROUP: u16 = 14;
const VERSION_INFO: u16 = 16;
/// gpui がウィンドウに付けるアイコンの番号。
const MAIN: u16 = 1;
/// 米国の英語と、UTF-16。
const LANGUAGE: u16 = 0x0409;
const UTF_16: u16 = 1200;

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=build.rs");
    // `.res` をそのまま受け取れるのは、MSVC のリンカだけ
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let icon = fs::read(ICON).expect("icon");
    let version = env::var("CARGO_PKG_VERSION").expect("version");
    // 空の資源で始まるのが、32 ビットの形の印
    let mut out = resource(0, 0, &[]);
    icon_into(&mut out, &icon);
    out.extend(resource(VERSION_INFO, MAIN, &version_info(&version)));
    let path = Path::new(&env::var("OUT_DIR").expect("out")).join("elecxide.res");
    fs::write(&path, out).expect("resource");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}

fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// 次のものが 4 の倍数の所から始まるようにする。
fn aligned(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}

fn resource(kind: u16, id: u16, body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend(32_u32.to_le_bytes());
    out.extend(words(&[0xffff, kind, 0xffff, id]));
    let language = if kind == 0 { 0 } else { LANGUAGE };
    // 資源の版、覚え方の印 (今の Windows は見ない)、言語、残りの 2 つの版
    out.extend(words(&[0, 0, 0, language, 0, 0, 0, 0]));
    out.extend(body);
    aligned(out)
}

/// `.ico` は、絵ごとに 16 バイトの見出しがあり、終わりの 4 バイトが絵の場所。資源では、それが絵の番号 2 バイトになる。
fn icon_into(out: &mut Vec<u8>, icon: &[u8]) {
    let count = u16::from_le_bytes([icon[4], icon[5]]);
    let mut group = icon[..6].to_vec();
    for n in 0..count {
        let entry = &icon[6 + usize::from(n) * 16..][..16];
        let number = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| entry[at + i])) as usize;
        out.extend(resource(ICON_IMAGE, n + 1, &icon[number(12)..][..number(8)]));
        group.extend(&entry[..12]);
        group.extend((n + 1).to_le_bytes());
    }
    out.extend(resource(ICON_GROUP, MAIN, &group));
}

/// 名前と値と、その中に並ぶもの。長さは、終わりの埋め草を含まない。
fn block(name: &str, value: &[u8], is_text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut body = words(&name.encode_utf16().chain([0]).collect::<Vec<_>>());
    // 前にある 6 バイトの分も数えてそろえる
    body.resize((body.len() + 6).next_multiple_of(4) - 6, 0);
    body.extend(value);
    for block in inside {
        body.resize((body.len() + 6).next_multiple_of(4) - 6, 0);
        body.extend(block);
    }
    let length = if is_text { value.len() / 2 } else { value.len() };
    let mut out = words(&[(body.len() + 6) as u16, length as u16, u16::from(is_text)]);
    out.extend(body);
    out
}

/// `VS_VERSIONINFO`。
fn version_info(version: &str) -> Vec<u8> {
    let mut parts = version.split(['.', '-', '+']).map(|part| part.parse::<u16>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    let [major, minor, patch] = [next(), next(), next()];
    let number = [minor, major, 0, patch];
    let mut fixed = 0xFEEF_04BD_u32.to_le_bytes().to_vec();
    fixed.extend(0x0001_0000_u32.to_le_bytes());
    fixed.extend(words(&[number, number].concat()));
    // 印の覆い、印、OS (NT)、種類 (アプリ)、細かい種類、日時
    fixed.extend([0x3f_u32, 0, 0x0004_0004, 1, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()));
    let text = |name: &str, value: &str| {
        block(name, &words(&value.encode_utf16().chain([0]).collect::<Vec<_>>()), true, &[])
    };
    let texts = [
        text("CompanyName", "elecxzy project"),
        text("FileDescription", "elecxide"),
        text("FileVersion", version),
        text("InternalName", "elecxide"),
        text("LegalCopyright", "Copyright (c) 2026-2027 elecxzy project"),
        text("OriginalFilename", "elecxide.exe"),
        text("ProductName", "elecxide"),
        text("ProductVersion", version),
    ];
    let table = block(&format!("{LANGUAGE:04x}{UTF_16:04x}"), &[], true, &texts);
    let strings = block("StringFileInfo", &[], true, &[table]);
    let languages = block("Translation", &words(&[LANGUAGE, UTF_16]), false, &[]);
    let names = block("VarFileInfo", &[], true, &[languages]);
    block("VS_VERSION_INFO", &fixed, false, &[strings, names])
}
