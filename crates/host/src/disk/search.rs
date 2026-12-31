//! フォルダの下を裏で調べる。見つけた分から知らせ、いつでも止められる。

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::Instant;

use constants::search::{
    BATCH_FILES, BATCH_TIME, BINARY_HEAD_BYTES, LINE_BYTES, MAX_FILE_BYTES, MAX_MATCHES, MAX_PROJECT_FILES,
    MAX_WORKERS, QUEUE_PER_WORKER, SKIPPED_DIRS,
};
use editor::{FileMatches, GrepQuery, MatchedLine, SearchEnd, SearchSummary};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{DirEntry, WalkBuilder};
use text::{Pattern, normalize_newlines};

use crate::process::control::Control;
use crate::{codec, local, repository};

/// `.gitignore` に従い、名前の順にたどる。リンクはたどらない。
fn walk(dir: &Path) -> impl Iterator<Item = Result<DirEntry, ignore::Error>> {
    let excluded = repository::excludes(dir).map(|(root, file)| {
        let mut rules = GitignoreBuilder::new(root);
        // 読めない行は無いものとする
        rules.add(file);
        rules.build().unwrap_or_else(|_| Gitignore::empty())
    });
    let excluded = excluded.unwrap_or_else(Gitignore::empty);
    let is_wanted = move |entry: &DirEntry| {
        let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
        let is_skipped = is_dir && SKIPPED_DIRS.iter().any(|d| entry.file_name() == *d);
        entry.depth() == 0 || !is_skipped && !excluded.matched(entry.path(), is_dir).is_ignore()
    };
    WalkBuilder::new(dir)
        .hidden(false)
        .follow_links(false)
        // 任せると、`.git` に書いてある先がネットワークの上でも読みに行く
        .git_exclude(false)
        .sort_by_file_name(Ord::cmp)
        .filter_entry(is_wanted)
        .build()
}

/// `root` の下のファイルを、`/` 区切りの相対パスで知らせる。上限で止めたら `true`。
pub fn list_files(root: &Path, control: &Control, mut found: impl FnMut(Vec<String>)) -> bool {
    let mut batch = Vec::new();
    let (mut total, mut last) = (0, Instant::now());
    for entry in walk(root).flatten() {
        if control.is_stopped() {
            return false;
        }
        if entry.file_type().is_some_and(|t| t.is_file())
            && let Ok(relative) = entry.path().strip_prefix(root)
            && let Some(name) = relative.to_str()
        {
            if total == MAX_PROJECT_FILES {
                found(batch);
                return true;
            }
            total += 1;
            batch.push(name.replace(std::path::MAIN_SEPARATOR, "/"));
        }
        if batch.len() >= BATCH_FILES || !batch.is_empty() && last.elapsed() >= BATCH_TIME {
            found(std::mem::take(&mut batch));
            last = Instant::now();
        }
    }
    found(batch);
    false
}

/// `*` と `?` を使える名前の指定を、`;` か空白で並べたもの。空ならどれにも合う。
struct Names(Vec<Pattern>);

impl Names {
    fn parse(spec: &str) -> Result<Self, String> {
        if spec.contains(['/', '\\']) {
            return Err(format!("File patterns match names only, not paths: {spec}"));
        }
        let globs = spec.split([';', ' ']).filter(|g| !g.is_empty());
        let patterns = globs.map(|glob| {
            // `*.*` は拡張子の無い名前にも合う (Windows の決まり)
            let (glob, end) = glob.strip_suffix(".*").map_or((glob, ""), |stem| (stem, r"(\..*)?"));
            let escaped: String = glob
                .chars()
                .map(|c| match c {
                    '*' => ".*".into(),
                    '?' => ".".into(),
                    c => regex_escape(c),
                })
                .collect();
            Pattern::regexp(&format!("(?i)^{escaped}{end}$"), true).map_err(|e| e.to_string())
        });
        Ok(Self(patterns.collect::<Result<_, _>>()?))
    }

    fn matches(&self, name: &str) -> bool {
        self.0.is_empty() || self.0.iter().any(|p| p.matches_in(name).next().is_some())
    }
}

fn regex_escape(c: char) -> String {
    if c.is_ascii_punctuation() { format!("\\{c}") } else { c.into() }
}

/// 1 つのファイルを調べた結果。
enum Looked {
    Text(Option<FileMatches>),
    Binary,
    TooLarge,
    Unreadable,
}

fn look(path: &Path, dir: &Path, pattern: &Pattern) -> Looked {
    let read = || -> std::io::Result<Result<Vec<u8>, Looked>> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Ok(Err(Looked::Unreadable));
        }
        if meta.len() > MAX_FILE_BYTES {
            return Ok(Err(Looked::TooLarge));
        }
        let mut bytes = Vec::new();
        Read::by_ref(&mut file).take(BINARY_HEAD_BYTES).read_to_end(&mut bytes)?;
        if bytes.contains(&0) && !codec::is_utf16(&bytes) {
            return Ok(Err(Looked::Binary));
        }
        let Some(rest) = local::read_within(file, MAX_FILE_BYTES.saturating_sub(bytes.len() as u64))? else {
            return Ok(Err(Looked::TooLarge));
        };
        bytes.extend(rest);
        Ok(Ok(bytes))
    };
    let bytes = match read() {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(skipped)) => return skipped,
        Err(_) => return Looked::Unreadable,
    };
    let decoded = codec::decode(bytes);
    if decoded.lossy {
        return Looked::Binary;
    }
    let content = normalize_newlines(decoded.content);
    // 文字のままの検索は改行をまたがないので、無いファイルを 1 度で飛ばせる
    if !pattern.is_regexp() && pattern.matches_in(&content).next().is_none() {
        return Looked::Text(None);
    }
    let lines: Vec<_> = content.split('\n').enumerate().filter_map(|(i, l)| matched(i, l, pattern)).collect();
    let relative = path.strip_prefix(dir).unwrap_or(path);
    Looked::Text((!lines.is_empty()).then(|| FileMatches {
        path: path.to_owned(),
        name: relative.display().to_string(),
        encoding: decoded.encoding,
        lines,
    }))
}

/// 空でない一致。空の一致しか無ければ、行に 1 つだけ。
fn matched(line: usize, content: &str, pattern: &Pattern) -> Option<MatchedLine> {
    let mut all = pattern.matches_in(content).peekable();
    let first = all.peek()?.clone();
    let mut found: Vec<_> = all.filter(|m| !m.is_empty()).collect();
    if found.is_empty() {
        found.push(first);
    }
    let shown = &content[..content.floor_char_boundary(LINE_BYTES)];
    Some(MatchedLine { line, text: shown.to_owned(), is_cut: shown.len() < content.len(), found })
}

/// 検索する。`found` には、ファイルの名前の順に渡す。
pub fn grep(query: &GrepQuery, control: &Control, mut found: impl FnMut(Vec<FileMatches>)) -> SearchSummary {
    let mut summary = SearchSummary::default();
    let failed = |reason: String| SearchSummary { end: SearchEnd::Failed(reason), ..Default::default() };
    if !fs::metadata(&query.dir).is_ok_and(|m| m.is_dir()) {
        return failed(format!("{} is not a directory", query.dir.display()));
    }
    let names = match Names::parse(&query.files) {
        Ok(names) => names,
        Err(reason) => return failed(reason),
    };
    let pattern = match query.pattern() {
        Ok(pattern) => pattern,
        Err(reason) => return failed(reason),
    };

    let workers = thread::available_parallelism().map_or(1, usize::from).min(MAX_WORKERS);
    let done = AtomicBool::new(false);
    let is_over = || control.is_stopped() || done.load(Relaxed);
    let (links, unreadable) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let (paths, queue): (SyncSender<(usize, PathBuf)>, _) = sync_channel(workers * QUEUE_PER_WORKER);
    let queue = Mutex::new(queue);
    thread::scope(|scope| {
        let (looked, results): (_, Receiver<(usize, Looked)>) = sync_channel(workers * QUEUE_PER_WORKER);
        let (names, pattern, queue, is_over) = (&names, &pattern, &queue, &is_over);
        let (links, unreadable) = (&links, &unreadable);
        scope.spawn(move || {
            let mut index = 0;
            for entry in walk(&query.dir).take_while(|_| !is_over()) {
                let Ok(entry) = entry else {
                    unreadable.fetch_add(1, Relaxed);
                    continue;
                };
                let kind = entry.file_type();
                if kind.is_some_and(|t| t.is_symlink()) {
                    links.fetch_add(1, Relaxed);
                }
                let is_wanted =
                    kind.is_some_and(|t| t.is_file()) && names.matches(&entry.file_name().to_string_lossy());
                if is_wanted && paths.send((index, entry.into_path())).is_err() {
                    return;
                }
                index += usize::from(is_wanted);
            }
        });
        for _ in 0..workers {
            let looked = looked.clone();
            scope.spawn(move || {
                loop {
                    let next = queue.lock().ok().and_then(|q| q.recv().ok());
                    let Some((index, path)) = next else { return };
                    let result =
                        if is_over() { Looked::Text(None) } else { look(&path, &query.dir, pattern) };
                    if looked.send((index, result)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(looked);

        // 先に終わったものは、順が来るまで待たせる
        let (mut waiting, mut next) = (BTreeMap::new(), 0);
        let (mut batch, mut last) = (Vec::new(), Instant::now());
        for (index, result) in results {
            waiting.insert(index, result);
            while let Some(result) = waiting.remove(&next) {
                next += 1;
                if is_over() {
                    continue;
                }
                match result {
                    Looked::Binary => summary.binary += 1,
                    Looked::TooLarge => summary.too_large += 1,
                    Looked::Unreadable => summary.unreadable += 1,
                    Looked::Text(None) => {}
                    Looked::Text(Some(mut file)) => {
                        summary.files += 1;
                        for i in 0..file.lines.len() {
                            summary.matches += file.lines[i].found.len();
                            if summary.matches >= MAX_MATCHES {
                                file.lines.truncate(i + 1);
                                summary.end = SearchEnd::Limit;
                                done.store(true, Relaxed);
                                break;
                            }
                        }
                        batch.push(file);
                    }
                }
            }
            if !batch.is_empty() && last.elapsed() >= BATCH_TIME {
                found(std::mem::take(&mut batch));
                last = Instant::now();
            }
        }
        if !batch.is_empty() && !control.is_stopped() {
            found(batch);
        }
    });
    if control.is_stopped() {
        summary.end = SearchEnd::Killed;
    }
    summary.links = links.into_inner();
    summary.unreadable += unreadable.into_inner();
    summary
}
