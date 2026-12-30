//! elecdex の翻訳の用意を調べ、使えるものを決める。
//!
//! 読むだけで、書かない。約束された形ではないので、読めないものは「使えない」とし、直し方を 1 行で言う。

use std::path::{Path, PathBuf};

use constants::translate::{CONTEXT, CONTEXT_MAX, CONTEXT_MIN};
use serde_json::Value;

use crate::{Launch, Origin, Refusal};

/// ファイルを見る口。
pub trait Files {
    fn is_dir(&self, path: &Path) -> bool;
    /// 小さいファイルの中身。
    fn read(&self, path: &Path) -> Option<String>;
    /// フォルダの中の名前。
    fn list(&self, dir: &Path) -> Vec<String>;
    /// ファイルの大きさ。ファイルでなければ `None`。
    fn size(&self, path: &Path) -> Option<u64>;
}

/// 使うもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setup {
    /// 使う人が動かしているサーバー。
    External(Origin),
    Own(Engine),
}

/// 自分で起こすもの。これが変われば、起こし直す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Engine {
    pub model: PathBuf,
    pub bytes: u64,
    pub context: u32,
    /// 試す順。1 つ以上ある。
    pub attempts: Vec<Attempt>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub program: PathBuf,
    pub is_cpu_only: bool,
}

impl Engine {
    pub fn launch(&self, attempt: &Attempt, port: u16, key: &str) -> Launch {
        Launch::new(&attempt.program, attempt.is_cpu_only, (&self.model, self.context), port, key)
    }
}

const NOT_FOUND: &str = "elecdex not found: install elecdex and set up its TRANSLATE pane";
const NOT_SET_UP: &str = "elecdex TRANSLATE is not set up: run SETUP in its TRANSLATE pane";
const NO_ENGINE: &str = "elecdex TRANSLATE engine not found: fetch it in elecdex";
const NOT_LOCAL: &str =
    "elecdex TRANSLATE server is not on this PC: only a server on this PC can be used for translation";
const ON_NETWORK: &str = "elecdex TRANSLATE files are on a network path: not supported";

const PROGRAM: &str = "llama-server.exe";
const DEFAULT_MODEL: &str = "plamo3-2b-q4km";

/// 選んである設定。無いか壊れているものは、elecdex の既定。
struct Chosen {
    model: String,
    context: u32,
    uses_gpu: bool,
}

/// `home` は、elecdex のフォルダのあるフォルダ (`%APPDATA%`)。
pub fn find(home: &Path, files: &dyn Files) -> Result<Setup, String> {
    // 触るだけで、相手に認証情報を送ってしまう
    if matches!(home.as_os_str().as_encoded_bytes(), [b'\\' | b'/', b'\\' | b'/', ..]) {
        return Err(ON_NETWORK.into());
    }
    let root = home.join("elecdex");
    if home.as_os_str().is_empty() || !files.is_dir(&root) {
        return Err(NOT_FOUND.into());
    }
    let root = root.as_path();
    let known = read(files, &root.join("translate").join("engine.json"));
    let source = known.get("source").and_then(Value::as_str).unwrap_or_default();
    if source == "external" {
        let origin = known.pointer("/external/origin").and_then(Value::as_str).unwrap_or_default();
        let origin = Origin::parse(origin).map_err(|refusal| match refusal {
            Refusal::NotLocal => NOT_LOCAL.to_owned(),
            Refusal::Invalid(why) => format!("elecdex TRANSLATE server address is not usable: {why}"),
        });
        return Ok(Setup::External(origin?));
    }
    if source != "fetched" && source != "own" {
        return Err(NOT_SET_UP.into());
    }
    let chosen = chosen(&read(files, &root.join("settings.json")));
    let installed = known.get("installed").and_then(Value::as_object).filter(|all| !all.is_empty());
    let installed = installed.ok_or(NOT_SET_UP)?;
    let model = installed.get(&chosen.model).and_then(|model| model.get("bytes")?.as_u64());
    let (model, bytes) =
        model.and_then(|bytes| model_of(root, files, &chosen.model, bytes)).ok_or_else(|| {
            format!("elecdex TRANSLATE model {} is not in place: fetch it in elecdex", chosen.model)
        })?;
    let devices = known.get("devices").unwrap_or(&Value::Null);
    let attempts = if source == "own" {
        built(files, known.get("own").unwrap_or(&Value::Null), devices, chosen.uses_gpu)
    } else {
        fetched(root, files, devices, chosen.uses_gpu)
    };
    if attempts.is_empty() {
        return Err(NO_ENGINE.into());
    }
    Ok(Setup::Own(Engine { model, bytes, context: chosen.context, attempts }))
}

fn read(files: &dyn Files, path: &Path) -> Value {
    files.read(path).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn chosen(settings: &Value) -> Chosen {
    let get = |name: &str| settings.get("translate").and_then(|t| t.get(name));
    // フォルダの名前にするので、外へ出られるものは使わない
    let is_plain = |id: &&str| {
        id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) && id.bytes().any(|b| b != b'.')
    };
    let model = get("modelId").and_then(Value::as_str).filter(is_plain).unwrap_or(DEFAULT_MODEL);
    let context = get("ctx").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    Chosen {
        model: model.to_owned(),
        context: context.filter(|n| (CONTEXT_MIN..=CONTEXT_MAX).contains(n)).unwrap_or(CONTEXT),
        uses_gpu: get("device").and_then(Value::as_str) != Some("cpu"),
    }
}

/// 1 つだけある GGUF。大きさが記録と違えば、取っている途中か壊れている。
fn model_of(root: &Path, files: &dyn Files, id: &str, bytes: u64) -> Option<(PathBuf, u64)> {
    let dir = root.join("translate").join("models").join(id);
    let mut names = files.list(&dir);
    names.retain(|name| name.to_ascii_lowercase().ends_with(".gguf"));
    let [name] = &names[..] else { return None };
    let path = dir.join(name);
    (bytes > 0 && files.size(&path) == Some(bytes)).then_some((path, bytes))
}

/// elecdex が取ってきたもの。使える中で、いちばん新しいもの。
fn fetched(root: &Path, files: &dyn Files, devices: &Value, uses_gpu: bool) -> Vec<Attempt> {
    let dir = root.join("translate").join("engine");
    let number = |name: &String| {
        let digits = name.strip_prefix('b').filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
        Some((digits.parse::<u64>().ok()?, name.clone()))
    };
    let mut builds: Vec<_> = files.list(&dir).iter().filter_map(number).collect();
    builds.sort_unstable_by(|a, b| b.cmp(a));
    let usable = |build: &str, kind: &str| {
        let program = dir.join(build).join(format!("win32-x64-{kind}")).join(PROGRAM);
        files.size(&program).map(|_| program)
    };
    let found = builds.iter().find_map(|(_, build)| {
        let (gpu, cpu) = (usable(build, "vulkan"), usable(build, "cpu"));
        let runs_on_gpu = uses_gpu && gpu.as_ref().is_some_and(|gpu| has_device(devices, build, gpu));
        let last = cpu.or_else(|| gpu.clone())?;
        Some(plan(gpu.filter(|_| runs_on_gpu), last))
    });
    found.unwrap_or_default()
}

/// 使う人が自分で用意したもの。
fn built(files: &dyn Files, own: &Value, devices: &Value, uses_gpu: bool) -> Vec<Attempt> {
    let path = own.get("path").and_then(Value::as_str).filter(|path| is_program(path)).map(PathBuf::from);
    let Some(program) = path.filter(|path| files.size(path).is_some()) else { return Vec::new() };
    let build = own.get("build").and_then(Value::as_str);
    let runs_on_gpu = uses_gpu && build.is_some_and(|build| has_device(devices, build, &program));
    plan(runs_on_gpu.then(|| program.clone()), program)
}

/// GPU で動かせなくても、CPU で動かし直す。
fn plan(gpu: Option<PathBuf>, last: PathBuf) -> Vec<Attempt> {
    let gpu = gpu.map(|program| Attempt { program, is_cpu_only: false });
    gpu.into_iter().chain([Attempt { program: last, is_cpu_only: true }]).collect()
}

/// ドライブから書いた `llama-server.exe` か。ネットワークの上や、今いる場所で意味の変わるものは動かさない。
fn is_program(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    matches!(path.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic())
        && name.eq_ignore_ascii_case(PROGRAM)
}

/// 使える GPU があると、elecdex が確かめているか。
fn has_device(devices: &Value, build: &str, program: &Path) -> bool {
    let same = |s: &str| s.replace('/', "\\").to_lowercase();
    let wanted = same(&format!("{build}:{}", program.display()));
    let mut all = devices.as_object().into_iter().flatten();
    all.any(|(key, found)| same(key) == wanted && found.as_array().is_some_and(|f| !f.is_empty()))
}
