//! 信頼していない保管庫で git を安全に使うための引数と、設定の検査。元: elecxzy `electron/main/gitSafeArgs.ts`
//!
//! 保管庫の中の設定・フック・サブモジュールは、git に任意のコマンドを実行させられる。だから書き込む操作は、
//! 使う人が保管庫を信頼するまで行わない。見るだけの操作は、実行につながるものを止めたうえで行う。

use std::collections::{BTreeMap, BTreeSet};

/// 見るだけのもの。これ以外は書き込みとして信頼を求める。
const READS: &[&str] = &["status", "diff", "show", "log"];
/// どの保管庫でも付ける。履歴は独自の形で読むので、署名の検査 (プログラムの実行) は要らない。
/// `diff` は、見るだけでも索引を書き直す。`GIT_OPTIONAL_LOCKS` では止まらない。
const ALWAYS: &[&str] = &[
    "-c",
    "log.showSignature=false",
    "-c",
    "i18n.logOutputEncoding=UTF-8",
    "-c",
    "diff.autoRefreshIndex=false",
];
/// `status` が `core.fsmonitor` のコマンドを、`diff` が索引を書き戻すときのフックを実行しないようにする。
const NO_COMMANDS: &[&str] = &["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null"];
/// 差分を見るだけで走る変換と、子の保管庫の設定を使わないようにする。
const PLAIN_DIFF: &[&str] = &["--no-ext-diff", "--no-textconv", "--submodule=short"];
/// 子の保管庫の作業ツリーに入らない。入ると、親からは見えない子の設定が使われる。
const OUTSIDE_SUBMODULES: &str = "--ignore-submodules=dirty";

/// 断る文に挙げる項目の数。
const SHOWN_KEYS: usize = 3;

/// すべての設定を、書いてある所と一緒に書き出させる。`refusal` に渡す。
pub const LIST_CONFIG: &[&str] = &["config", "--show-scope", "--no-includes", "-z", "--list"];

pub fn is_read(args: &[String]) -> bool {
    args.first().is_some_and(|sub| READS.contains(&sub.as_str()))
}

/// 見るだけの操作のうち、保管庫の設定を調べてからでないと走らせないもの。
///
/// 履歴はいつでも見せる。足りない中身を取りに行くと設定のコマンドが走るので、代わりにそれを止める (`NO_FETCH`)。
pub fn needs_check(args: &[String]) -> bool {
    args.first().is_some_and(|sub| matches!(sub.as_str(), "status" | "diff"))
}

/// 足りない中身を取りに行かせない環境変数。
pub const NO_FETCH: (&str, &str) = ("GIT_NO_LAZY_FETCH", "1");

/// 実際に渡す引数。信頼した保管庫では、使う人の設定をそのまま使う。
pub fn arguments(args: &[String], is_trusted: bool) -> Vec<String> {
    let mut all: Vec<&str> = ALWAYS.to_vec();
    let Some((sub, rest)) = args.split_first() else { return Vec::new() };
    if is_trusted {
        all.extend(args.iter().map(String::as_str));
    } else {
        all.extend(NO_COMMANDS);
        all.push(sub);
        // 引数の前に置かないと効かない
        if matches!(sub.as_str(), "diff" | "show") {
            all.extend(PLAIN_DIFF);
        }
        if matches!(sub.as_str(), "status" | "diff") {
            all.push(OUTSIDE_SUBMODULES);
        }
        all.extend(rest.iter().map(String::as_str));
    }
    all.into_iter().map(str::to_owned).collect()
}

/// 節と変数の 2 段だけなら、どれも安全な節。
const PLAIN_SECTIONS: &[&str] = &[
    "color",
    "gui",
    "i18n",
    "help",
    "column",
    "advice",
    "init",
    "rerere",
    "pack",
    "index",
    "feature",
    "fetch",
    "pull",
    "push",
    "status",
    "log",
    "tag",
    "commit",
    "blame",
    "grep",
    "rebase",
    "apply",
    "am",
    "receive",
    "gc",
    "merge",
    "diff",
    "extensions",
    "maintenance",
    "commitgraph",
];
const CORE: &[&str] = &[
    "repositoryformatversion",
    "filemode",
    "bare",
    "logallrefupdates",
    "symlinks",
    "ignorecase",
    "precomposeunicode",
    "autocrlf",
    "eol",
    "safecrlf",
    "longpaths",
    "quotepath",
    "checkstat",
    "trustctime",
    "fscache",
    "untrackedcache",
    "splitindex",
    "sparsecheckout",
    "sparsecheckoutcone",
    "compression",
    "loosecompression",
    "abbrev",
    "commentchar",
    "commentstring",
    "whitespace",
    "protecthfs",
    "protectntfs",
    "hidedotfiles",
    "multipackindex",
    "commitgraph",
    "preloadindex",
    "bigfilethreshold",
    "warnambiguousrefs",
    "excludesfile",
    "attributesfile",
    "worktree",
];
const REMOTE: &[&str] = &[
    "url",
    "pushurl",
    "fetch",
    "push",
    "tagopt",
    "prune",
    "prunetags",
    "mirror",
    "skipdefaultupdate",
    "skipfetchall",
    "promisor",
    "partialclonefilter",
];
const SUBMODULE: &[&str] = &["active", "recurse", "fetchjobs", "propagatebranches"];
const ONE_SUBMODULE: &[&str] = &["url", "active", "branch", "shallow", "ignore", "fetchrecursesubmodules"];
const LFS: &[&str] = &[
    "repositoryformatversion",
    "url",
    "pushurl",
    "locksverify",
    "fetchinclude",
    "fetchexclude",
    "allowincompletepush",
    "setlockablereadonly",
];

/// 見るだけの操作で使われても、何も実行しないと分かっている項目か。
///
/// 危ないものを挙げる書き方では抜けが続いたので、知っている安全なものだけを通す。
fn is_harmless(key: &str) -> bool {
    let lower = |s: &str| s.to_ascii_lowercase();
    let Some((section, rest)) = key.split_once('.') else { return false };
    let (sub, name) = rest.rsplit_once('.').map_or((None, rest), |(sub, name)| (Some(sub), name));
    let (section, name) = (lower(section), lower(name));
    let name = name.as_str();
    match (section.as_str(), sub) {
        // フック・エディタ・ページャは書き込むときか、端末でしか使われない。fsmonitor は引数で止める
        ("core", None) => {
            CORE.contains(&name) || matches!(name, "hookspath" | "editor" | "pager" | "fsmonitor")
        }
        ("sequence", None) => name == "editor",
        ("mailmap", None) => true,
        ("gpg" | "pager" | "alias", _) => true,
        ("remote", Some(_)) => REMOTE.contains(&name),
        ("branch", Some(_)) | ("maintenance" | "commitgraph" | "color", Some(_)) => true,
        ("user", None) => matches!(name, "name" | "email" | "signingkey" | "useconfigonly"),
        ("submodule", None) => SUBMODULE.contains(&name),
        ("submodule", Some(_)) => ONE_SUBMODULE.contains(&name) || name == "update",
        ("lfs", None) => LFS.contains(&name),
        ("lfs", Some(_)) => matches!(name, "access" | "locksverify"),
        (section, None) => PLAIN_SECTIONS.contains(&section),
        _ => false,
    }
}

/// 見るだけで、値のファイルを読む項目。
fn is_path(key: &str) -> bool {
    let paths =
        ["core.excludesfile", "core.attributesfile", "core.worktree", "diff.orderfile", "mailmap.file"];
    paths.iter().any(|k| k.eq_ignore_ascii_case(key))
}

/// 設定のファイルが、保管庫の外を読ませるか。git は設定を書き出すだけでも読むので、git を動かす前に調べる。
///
/// どの項目のファイルを、どの操作が読むかは、git の版で変わる。だから項目を選ばず、ネットワークの上を指す値をすべて断る。
/// git と同じには読まない。迷うものは、読ませる方に数える。
pub fn reads_elsewhere(config: &str) -> bool {
    // 行の終わりの `\` は、次の行へ続く
    let config = config.to_ascii_lowercase().replace("\\\r\n", "").replace("\\\n", "");
    if config.lines().any(names_network) {
        return true;
    }
    let is_elsewhere = |(at, name): (usize, &str)| {
        let rest = config[at + name.len()..].lines().next().unwrap_or_default().trim_start();
        // `worktreeConfig` は別の項目
        rest.strip_prefix('=').is_some_and(|value| {
            let value = value.replace('"', "");
            value.contains('\\') || value.trim_start().starts_with("//")
        })
    };
    config.contains("[include") || config.match_indices("worktree").any(is_elsewhere)
}

/// `=` の後ろに、ネットワークの上のパスがあるか。押し出し先と取り込み元は、見るだけなら触らない。
fn names_network(line: &str) -> bool {
    line.match_indices('=').any(|(at, _)| {
        let name = line[..at].trim_end().rsplit(|c: char| !c.is_ascii_alphanumeric()).next();
        // 引用符は値のどこにでも書ける。`\\` は 1 つの `\` で、Windows はどちら向きの線も同じに読む
        let value = line[at + 1..].replace("\\\"", "").replace('"', "").replace("\\\\", "/");
        // `https://` は、そういう名前のフォルダにしかならない
        let is_path = |(at, _): (usize, &str)| !value[..at].ends_with(':');
        !matches!(name, Some("url" | "pushurl")) && value.match_indices("//").any(is_path)
    })
}

/// `LIST_CONFIG` の結果から、見るだけでも何かを実行しうる、保管庫の持ち込んだ項目を選ぶ。
///
/// 使う人自身の設定に同じ値があるものは、選ばない。`is_network` は、触るだけで認証情報を送ってしまうパスか。
pub fn risky_keys(config: &str, is_network: fn(&str) -> bool) -> Vec<String> {
    let mut own: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut brought: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    // 値は改行を含みうるので、行では区切らない
    let mut fields = config.split('\0');
    while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        match scope {
            "local" | "worktree" => brought.entry(key).or_default().push(value),
            "global" | "system" => _ = own.insert((key, value)),
            _ => {}
        }
    }
    let is_risky = |(key, values): &(&str, Vec<&str>)| {
        let is_harmless = is_harmless(key) && !(is_path(key) && values.iter().any(|v| is_network(v)));
        !is_harmless && !values.iter().all(|value| own.contains(&(*key, *value)))
    };
    brought.into_iter().filter(is_risky).map(|(key, _)| key.to_owned()).collect()
}

/// 書き込みを断る文。
pub const NOT_TRUSTED: &str = "This repository is not trusted";
/// 保管庫が、別の所にあるものを読ませるときの文。
pub const ELSEWHERE: &str = "Not trusted: this repository refers to files elsewhere";
/// 設定を読めなかったときの文。読めないまま通すと、検査が素通りする。`reason` は、止めたのか、壊れているのかを伝える。
pub fn unreadable(reason: &str) -> String {
    format!("Cannot read the settings of this repository (git 2.26 or later is needed): {reason}")
}

/// 見るだけの操作を断る文。
pub fn refusal(risky: &[String]) -> String {
    let mut shown = risky.iter().take(SHOWN_KEYS).map(String::as_str).collect::<Vec<_>>().join(", ");
    if risky.len() > SHOWN_KEYS {
        shown += &format!(", … {} more", risky.len() - SHOWN_KEYS);
    }
    format!("Not trusted: its settings can run commands ({shown})")
}
