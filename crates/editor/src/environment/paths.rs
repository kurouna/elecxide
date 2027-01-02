//! パスの文字の上での扱い。ディスクには触らない。

use std::path::{Component, Path, PathBuf, is_separator};

use constants::display::SHORT_DIR_PARTS;

use crate::environment::Environment;

/// 前後の空白を除く。Windows では、エクスプローラーの「パスのコピー」が付ける引用符も。名前には使えない文字。
fn bare(input: &str) -> &str {
    let input = input.trim();
    if is_separator('\\') { input.trim_matches('"') } else { input }
}

/// 打ち込んだパスを絶対パスにする。`~` は家、相対パスは `base` から。`.` と `..` は畳む。
pub(crate) fn resolve(input: &str, base: &Path, env: &Environment) -> PathBuf {
    let input = bare(input);
    let joined = match input.strip_prefix('~') {
        Some("") => env.home.clone(),
        Some(rest) if rest.starts_with(is_separator) => env.home.join(rest.trim_start_matches(is_separator)),
        _ => join(base, Path::new(input)),
    };
    clean(&joined)
}

/// `path` を `base` から数える。返すものは、`base` が絶対パスなら必ず絶対パスになる。
///
/// `C:a` のようにドライブだけを書いたものは、OS に任せるとプログラムを起こしたフォルダから数えられ、行き先が
/// 起こし方で変わる。同じドライブなら `base` から、違うドライブならその根から数える。
pub fn join(base: &Path, path: &Path) -> PathBuf {
    let mut parts = path.components();
    let Some(Component::Prefix(drive)) = parts.next().filter(|_| !path.has_root()) else {
        return base.join(path);
    };
    let is_same = |own: Component<'_>| own.as_os_str().eq_ignore_ascii_case(drive.as_os_str());
    let from = match base.components().next() {
        Some(own) if is_same(own) => base.to_owned(),
        _ => Path::new(drive.as_os_str()).join(std::path::MAIN_SEPARATOR_STR),
    };
    from.join(parts.as_path())
}

/// 打ち込んだフォルダ。ネットワークの上のものなら `None`。
///
/// 打った文字でも確かめる。書きかけの `\\host` は、絶対パスにするとこの計算機の中に見える。
pub(crate) fn resolve_nearby(input: &str, base: &Path, env: &Environment) -> Option<PathBuf> {
    let is_near = |path: &Path| !is_network(path);
    is_near(Path::new(bare(input))).then(|| resolve(input, base, env)).filter(|dir| is_near(dir))
}

/// 区切りを OS のものにそろえ、`.` と `..` を畳む。
pub(crate) fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            Component::ParentDir if out.has_root() => {}
            part => out.push(part),
        }
    }
    out
}

/// 打ち込んだ名前の行き先。名前に使えないものは断る。
///
/// Windows では、`memo:1.txt` は `memo` の陰に隠れ、終わりの `.` と空白は落ち、`nul` に書いたものは消える。
/// Windows 10 までは、`nul.txt` も `nul` と同じ。途中のフォルダは、もうあるものかもしれないので、そこまでは断らない。
pub(crate) fn named(path: &Path) -> Result<String, String> {
    let is_bad = |name: &str| {
        name.contains(|c: char| r#"<>:"|?*"#.contains(c) || c.is_control())
            || name.ends_with(['.', ' '])
            || is_device(name)
    };
    let stem = |name: &str| name.split('.').next().unwrap_or_default().trim_end().to_owned();
    let names = path.components().filter_map(|part| match part {
        Component::Normal(name) => Some(name.to_string_lossy()),
        _ => None,
    });
    let names: Vec<_> = names.filter(|_| is_separator('\\')).collect();
    let bad = names.iter().find(|name| is_bad(name));
    match bad.or(names.last().filter(|name| is_device(&stem(name)))) {
        Some(name) => Err(format!("Invalid file name: {name}")),
        None => Ok(path.to_string_lossy().into_owned()),
    }
}

/// Windows が機器に付けている名前か。
fn is_device(name: &str) -> bool {
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
    const PORTS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "¹", "²", "³"];
    let lower = name.to_ascii_lowercase();
    let port = lower.strip_prefix("com").or_else(|| lower.strip_prefix("lpt"));
    DEVICES.contains(&&*lower) || port.is_some_and(|n| PORTS.contains(&n))
}

/// 名前ごとに比べる。区切りは、書いたものによって `/` のことも `\` のこともある。`//host/share` は 1 つの名前に数える。
pub(crate) fn same_file(a: &Path, b: &Path, env: &Environment) -> bool {
    let is_same = |(a, b): (Component<'_>, Component<'_>)| {
        let (a_name, b_name) = (a.as_os_str().to_string_lossy(), b.as_os_str().to_string_lossy());
        match (a, b) {
            (Component::Prefix(_), Component::Prefix(_)) => {
                is_same_ignoring_case(&a_name.replace('/', "\\"), &b_name.replace('/', "\\"))
            }
            _ => is_same_ignoring_case(&a_name, &b_name),
        }
    };
    a == b
        || env.ignore_path_case
            && a.components().count() == b.components().count()
            && a.components().zip(b.components()).all(is_same)
}

/// 大文字と小文字を区別しないファイルシステムで、同じ名前になるか。
pub fn is_same_ignoring_case(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (a.chars(), b.chars());
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if is_same_letter(a, b) => {}
            _ => return false,
        }
    }
}

/// 大文字と小文字の対か。片道だけの対は違う文字。ケルビン記号 (U+212A) は小文字にすると `k` だが、別の名前になる。
fn is_same_letter(a: char, b: char) -> bool {
    let is_pair =
        |upper: char, lower: char| upper.to_lowercase().eq([lower]) && lower.to_uppercase().eq([upper]);
    a == b || is_pair(a, b) || is_pair(b, a)
}

/// `path` が `dir` 自身か、その中にあるなら、`dir` からの相対パス。
pub(crate) fn below(path: &Path, dir: &Path, env: &Environment) -> Option<PathBuf> {
    let mut inner = path.components();
    for part in dir.components() {
        let same = |a: Component<'_>| same_file(Path::new(&a), Path::new(&part), env);
        inner.next().filter(|a| same(*a))?;
    }
    Some(inner.as_path().to_owned())
}

/// `from` を `to` に変えたときの、`path` の新しい名前。関わりが無ければ `None`。
pub(crate) fn moved(path: &Path, from: &Path, to: &Path, env: &Environment) -> Option<PathBuf> {
    below(path, from, env).map(|rest| under(to, &rest))
}

/// `dir` の下の `rest`。空なら `dir` そのもの。ただつなぐと、終わりに区切りが付く。
pub(crate) fn under(dir: &Path, rest: &Path) -> PathBuf {
    if rest.as_os_str().is_empty() { dir.to_owned() } else { dir.join(rest) }
}

/// `base` から数えたパス。区切りはどの OS でも `/`。ドライブが違えば、絶対パスのまま。
pub(crate) fn relative(path: &Path, base: &Path, env: &Environment) -> String {
    let (path_parts, base_parts): (Vec<_>, Vec<_>) =
        (path.components().collect(), base.components().collect());
    let is_same = |(a, b): &(&Component<'_>, &Component<'_>)| same_file(Path::new(a), Path::new(b), env);
    let common = path_parts.iter().zip(&base_parts).take_while(is_same).count();
    if common == 0 {
        return path.to_string_lossy().into_owned();
    }
    let ups = base_parts[common..].iter().map(|_| "..".into());
    let parts = ups.chain(path_parts[common..].iter().map(|part| part.as_os_str().to_string_lossy()));
    let parts: Vec<std::borrow::Cow<'_, str>> = parts.collect();
    if parts.is_empty() { ".".into() } else { parts.join("/") }
}

/// 家の中なら `~` から始める。
pub(crate) fn abbreviate(path: &Path, env: &Environment) -> String {
    let inside = below(path, &env.home, env).filter(|_| !env.home.as_os_str().is_empty());
    inside.map_or_else(|| path.to_owned(), |rest| under(Path::new("~"), &rest)).display().to_string()
}

/// 狭い所に出す形。深ければ、間のフォルダを省く。
pub(crate) fn short(dir: &Path, env: &Environment) -> String {
    let shown = abbreviate(dir, env);
    let parts: Vec<_> = Path::new(&shown).components().collect();
    // ドライブとその後の区切りで、先頭の 1 つと数える
    let head = parts.iter().take_while(|c| !matches!(c, Component::Normal(_))).count().max(1);
    if parts.len() <= head + SHORT_DIR_PARTS {
        return shown;
    }
    let join = |parts: &[Component<'_>]| parts.iter().collect::<PathBuf>();
    let tail = join(&parts[parts.len() - SHORT_DIR_PARTS + 1..]);
    join(&parts[..head]).join("…").join(tail).display().to_string()
}

/// 末尾に区切りの付いたフォルダの名前。
pub(crate) fn dir_label(dir: &Path) -> String {
    let mut s = dir.display().to_string();
    if !s.ends_with(is_separator) {
        s.push(std::path::MAIN_SEPARATOR);
    }
    s
}

/// 最後の名前。ドライブそのものには無いので、パスで呼ぶ。
pub(crate) fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// 打ち込んだ文字を、フォルダの部分と名前の部分に分ける。
pub(crate) fn split_name(input: &str) -> (&str, &str) {
    input.split_at(input.rfind(is_separator).map_or(0, |i| i + 1))
}

/// `\\host\share` の形。Windows は触るだけで相手に認証情報を送るので、自動では触らない。
///
/// `\\?\C:\` と `\\?\Volume{…}\` は、長いパスや、フォルダに割り当てたもののためのドライブの書き方なので、この PC の中。
/// 同じ頭でもほかのものは、どこを指すか分からないので触らない。
pub fn is_network(path: impl AsRef<Path>) -> bool {
    match path.as_ref().as_os_str().as_encoded_bytes() {
        path if path.starts_with(br"\\?\Volume{") => false,
        [b'\\', b'\\', b'?', b'\\', drive, b':', b'\\', ..] => !drive.is_ascii_alphabetic(),
        [b'\\' | b'/', b'\\' | b'/', ..] => true,
        _ => false,
    }
}
