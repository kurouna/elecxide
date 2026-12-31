//! プラグインのフォルダ。

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use constants::plugin::{COMPILE_TIMEOUT, DESCRIBE_TIMEOUT, MAX_FILE_BYTES, MAX_FILES};
use editor::is_network;
use plugin::{Found, Manifest, Program, Runtime, readable};

use crate::disk::local::{self, End};
use crate::plugins::runtime;
use crate::plugins::within::{WORKSHOP, within};
use crate::process::control::Control;

const SAMPLE_NAME: &str = "hello-world.wat";
const SAMPLE: &str = include_str!("../../../../examples/plugins/hello-world.wat");
const ON_NETWORK: &str = "The plugins folder is on a network, so it is not used";

/// フォルダのすぐ下のファイルを、名前の順に読む。リンクはたどらない。
pub fn load(dir: &Path, control: &Control) -> Result<Vec<Found>, String> {
    if is_network(dir) {
        return Err(ON_NETWORK.into());
    }
    if control.is_stopped() {
        return Err("Canceled".into());
    }
    let dir = &match local::end_of(dir) {
        End::Missing(new) => {
            make(&new).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
            new
        }
        end => real(dir, end)?,
    };
    let runtime = Arc::new(runtime()?);
    let reads = |name: &String| {
        Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|extension| runtime.reads(extension))
    };
    let entries = fs::read_dir(dir).map_err(|e| format!("Cannot read {}: {e}", dir.display()))?;
    let is_file = |entry: &fs::DirEntry| entry.file_type().is_ok_and(|kind| kind.is_file());
    let names = entries.flatten().filter(is_file).filter_map(|entry| entry.file_name().into_string().ok());
    let mut names: Vec<_> = names.filter(reads).collect();
    names.sort_unstable();
    let extra = names.split_off(names.len().min(MAX_FILES));
    let mut found: Vec<_> = names
        .into_iter()
        .take_while(|_| !control.is_stopped())
        .map(|file| Found { plugin: read(dir, &file, &runtime, control).map_err(|e| readable(&e)), file })
        .collect();
    found.extend(
        extra
            .into_iter()
            .take(1)
            .map(|file| Found { file, plugin: Err(format!("Only the first {MAX_FILES} files are read")) }),
    );
    Ok(found)
}

type Loaded = (Manifest, Arc<dyn Program>);

fn read(
    dir: &Path,
    file: &str,
    runtime: &Arc<impl Runtime + 'static>,
    control: &Control,
) -> Result<Loaded, String> {
    let (opened, _) = local::open_at(dir, &dir.join(file)).ok_or("It cannot be opened")?;
    let mut bytes = Vec::new();
    opened.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(|e| format!("It cannot be read: {e}"))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(format!("It is larger than {} MB", MAX_FILE_BYTES >> 20));
    }
    let runtime = runtime.clone();
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let program =
        WORKSHOP.or_leave(COMPILE_TIMEOUT, control, hasher.finish(), move || runtime.load(&bytes))?;
    let manifest = within(DESCRIBE_TIMEOUT, control, |brake| program.describe(brake))?;
    Ok((manifest, program))
}

/// フォルダがリンクなら、その先。設定をまとめて別の所に置く人がいる。先がネットワークの上なら使わない。
fn real(dir: &Path, end: End) -> Result<PathBuf, String> {
    match end {
        End::There(real) if local::is_dir(&real) => Ok(real),
        _ => Err(format!("{} is not a folder on this PC", dir.display())),
    }
}

/// 初めて使うときに、見本を入れて作る。消した見本は、作り直さない。
fn make(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(SAMPLE_NAME), SAMPLE)
}

/// 一覧で見せるもの。中の 1 つを指せば、フォルダの中身が開く。
pub fn locate(dir: &Path) -> Result<PathBuf, String> {
    if is_network(dir) {
        return Err(ON_NETWORK.into());
    }
    let end = local::end_of(dir);
    if matches!(end, End::Missing(_)) {
        let missing = "The plugins folder does not exist yet: it is made the first time plugins load (M-x enable-plugins)";
        return Err(missing.into());
    }
    let dir = &real(dir, end)?;
    let mut entries = fs::read_dir(dir).map_err(|e| format!("Cannot read {}: {e}", dir.display()))?;
    Ok(entries.find_map(Result::ok).map_or_else(|| dir.to_owned(), |entry| entry.path()))
}
