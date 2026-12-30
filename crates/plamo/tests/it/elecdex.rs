//! 元: elecxzy `electron/main/translate/elecdexDetect.test.ts`。ファイルは、試験が表で演じる。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use plamo::elecdex::{Attempt, Engine, Files, Setup, find};
use proptest::prelude::*;

const HOME: &str = "C:/home";
const MODEL: &str = "plamo3-2b-q4km";
const BYTES: usize = 64;
const NOT_SET_UP: &str = "elecdex TRANSLATE is not set up: run SETUP in its TRANSLATE pane";
const NO_MODEL: &str = "elecdex TRANSLATE model plamo3-2b-q4km is not in place: fetch it in elecdex";
const NO_ENGINE: &str = "elecdex TRANSLATE engine not found: fetch it in elecdex";

#[derive(Default)]
struct Fake {
    files: BTreeMap<PathBuf, String>,
    looked: RefCell<Vec<PathBuf>>,
}

impl Files for Fake {
    fn is_dir(&self, path: &Path) -> bool {
        self.looked.borrow_mut().push(path.into());
        self.files.keys().any(|file| file != path && file.starts_with(path))
    }

    fn read(&self, path: &Path) -> Option<String> {
        self.looked.borrow_mut().push(path.into());
        self.files.get(path).cloned()
    }

    fn list(&self, dir: &Path) -> Vec<String> {
        self.looked.borrow_mut().push(dir.into());
        let inside = self.files.keys().filter_map(|file| file.strip_prefix(dir).ok());
        let mut names: Vec<_> = inside
            .filter_map(|rest| Some(rest.components().next()?.as_os_str().to_string_lossy().into_owned()))
            .collect();
        names.dedup();
        names
    }

    fn size(&self, path: &Path) -> Option<u64> {
        self.looked.borrow_mut().push(path.into());
        self.files.get(path).map(|text| text.len() as u64)
    }
}

fn root() -> PathBuf {
    Path::new(HOME).join("elecdex")
}

fn model(id: &str) -> PathBuf {
    root().join("translate").join("models").join(id).join("plamo-3-translate.gguf")
}

fn program(build: &str, kind: &str) -> PathBuf {
    root()
        .join("translate")
        .join("engine")
        .join(build)
        .join(format!("win32-x64-{kind}"))
        .join("llama-server.exe")
}

impl Fake {
    /// モデルの置いてある所。
    fn new() -> Self {
        Self::default().with(model(MODEL), &"m".repeat(BYTES))
    }

    fn with(mut self, path: impl Into<PathBuf>, text: &str) -> Self {
        self.files.insert(path.into(), text.into());
        self
    }

    fn with_program(self, build: &str, kind: &str) -> Self {
        self.with(program(build, kind), "MZ")
    }

    fn known(self, json: &str) -> Self {
        self.with(root().join("translate").join("engine.json"), json)
    }

    /// 取ってきたことになっている。
    fn fetched(self, devices: &str) -> Self {
        let json = format!(
            r#"{{"source":"fetched","installed":{{"{MODEL}":{{"bytes":{BYTES}}}}},"devices":{devices}}}"#
        );
        self.known(&json)
    }

    fn settings(self, translate: &str) -> Self {
        self.with(root().join("settings.json"), &format!(r#"{{"translate":{translate}}}"#))
    }

    fn find(&self) -> Result<Setup, String> {
        find(Path::new(HOME), self)
    }

    #[track_caller]
    fn engine(&self) -> Engine {
        match self.find() {
            Ok(Setup::Own(engine)) => engine,
            other => panic!("{other:?}"),
        }
    }

    #[track_caller]
    fn attempts(&self) -> Vec<(PathBuf, bool)> {
        self.engine()
            .attempts
            .into_iter()
            .map(|Attempt { program, is_cpu_only }| (program, is_cpu_only))
            .collect()
    }
}

/// GPU の記録。
fn devices(build: &str, program: &str, found: &str) -> String {
    format!(r#"{{"{build}:{}":{found}}}"#, program.replace('\\', "\\\\"))
}

fn refused(message: &str) -> Result<Setup, String> {
    Err(message.into())
}

#[test]
fn nothing_works_without_elecdex() {
    let message = "elecdex not found: install elecdex and set up its TRANSLATE pane";
    assert_eq!(Fake::default().find(), refused(message));
    assert_eq!(find(Path::new(""), &Fake::new()), refused(message));
}

#[test]
fn a_network_folder_is_not_touched() {
    for home in ["\\\\server\\profiles\\me", "//server/profiles/me"] {
        let files = Fake::new();
        let message = "elecdex TRANSLATE files are on a network path: not supported";
        assert_eq!(find(Path::new(home), &files), refused(message));
        assert!(files.looked.borrow().is_empty());
    }
}

#[test]
fn it_must_be_set_up() {
    assert_eq!(Fake::new().find(), refused(NOT_SET_UP));
    for json in [
        "{broken",
        "[1,2]",
        r#"{"source":"cloud"}"#,
        r#"{"source":"fetched"}"#,
        r#"{"source":"fetched","installed":{}}"#,
        r#"{"source":"own","installed":[]}"#,
    ] {
        assert_eq!(Fake::new().known(json).find(), refused(NOT_SET_UP), "{json}");
    }
}

#[test]
fn the_model_must_be_whole() {
    let base = || Fake::default().with_program("b1", "cpu").fetched("{}");
    assert_eq!(base().find(), refused(NO_MODEL), "無い");
    assert_eq!(base().with(model(MODEL), "short").find(), refused(NO_MODEL), "大きさが違う");
    let two = base().with(model(MODEL), &"m".repeat(BYTES)).with(model(MODEL).with_file_name("b.GGUF"), "x");
    assert_eq!(two.find(), refused(NO_MODEL), "2 つある");
    let other = Fake::new()
        .with_program("b1", "cpu")
        .known(r#"{"source":"fetched","installed":{"other":{"bytes":1}}}"#);
    assert_eq!(other.find(), refused(NO_MODEL), "記録に無い");
    let zero = Fake::default().with(model(MODEL), "").with_program("b1", "cpu");
    let zero = zero.known(&format!(r#"{{"source":"fetched","installed":{{"{MODEL}":{{"bytes":0}}}}}}"#));
    assert_eq!(zero.find(), refused(NO_MODEL), "空");
}

#[test]
fn the_engine_must_be_there() {
    assert_eq!(Fake::new().fetched("{}").find(), refused(NO_ENGINE));
    let other = program("b1", "cpu").with_file_name("other.exe");
    assert_eq!(Fake::new().with(other, "MZ").fetched("{}").find(), refused(NO_ENGINE));
}

#[test]
fn the_gpu_is_tried_first_when_it_was_seen() {
    let base = || Fake::new().with_program("b12110", "vulkan").with_program("b12110", "cpu");
    let (gpu, cpu) = (program("b12110", "vulkan"), program("b12110", "cpu"));
    let seen = devices("b12110", &gpu.to_string_lossy().to_uppercase().replace('/', "\\"), r#"["Iris Xe"]"#);
    let seen = seen.replace("\"b12110", "\"B12110");
    let engine = base().fetched(&seen).engine();
    assert_eq!((engine.model, engine.bytes, engine.context), (model(MODEL), BYTES as u64, 16_384));
    assert_eq!(base().fetched(&seen).attempts(), [(gpu.clone(), false), (cpu.clone(), true)]);

    // 見つからなかった、調べていない、使わない設定
    let none = devices("b12110", &gpu.to_string_lossy(), "[]");
    assert_eq!(base().fetched(&none).attempts(), [(cpu.clone(), true)]);
    assert_eq!(base().fetched("null").attempts(), [(cpu.clone(), true)]);
    assert_eq!(base().fetched(&seen).settings(r#"{"device":"cpu"}"#).attempts(), [(cpu, true)]);
}

#[test]
fn the_gpu_build_can_run_without_the_gpu() {
    let only = Fake::new().with_program("b1", "vulkan").fetched("{}");
    assert_eq!(only.attempts(), [(program("b1", "vulkan"), true)]);
}

#[test]
fn the_newest_usable_build_is_used() {
    let files = Fake::new()
        .with_program("b9999", "cpu")
        .with_program("b12110", "cpu")
        .with(program("b20000", "cpu").with_file_name("readme.txt"), "")
        .with_program("b99999.part", "cpu")
        .with_program("b", "cpu")
        .fetched("{}");
    assert_eq!(files.attempts(), [(program("b12110", "cpu"), true)]);
}

#[test]
fn the_choices_made_in_elecdex_are_used() {
    let id = "plamo3-0.8b-q4km";
    let json = format!(
        r#"{{"source":"fetched","installed":{{"{MODEL}":{{"bytes":{BYTES}}},"{id}":{{"bytes":3}}}}}}"#
    );
    let base = || Fake::new().with(model(id), "abc").with_program("b1", "cpu").known(&json);
    let engine = base().settings(&format!(r#"{{"modelId":"{id}","ctx":4096}}"#)).engine();
    assert_eq!((engine.model, engine.bytes, engine.context), (model(id), 3, 4096));
    for broken in [
        r#"{"modelId":"../evil","ctx":-1}"#,
        r#"{"modelId":"..","ctx":1.5}"#,
        r#"{"modelId":"","ctx":9}"#,
        "5",
    ] {
        let engine = base().settings(broken).engine();
        assert_eq!((engine.model, engine.context), (model(MODEL), 16_384), "{broken}");
    }
}

#[test]
fn a_build_of_the_user_can_be_used() {
    let own = |path: &str, devices: &str| {
        let path = path.replace('\\', "\\\\");
        let json = format!(
            r#"{{"source":"own","own":{{"path":"{path}","build":"b9"}},"installed":{{"{MODEL}":{{"bytes":{BYTES}}}}},"devices":{devices}}}"#
        );
        Fake::new().with("D:\\my\\llama-server.exe", "MZ").with("D:\\my\\other.exe", "MZ").known(&json)
    };
    let mine = PathBuf::from("D:\\my\\llama-server.exe");
    let seen = devices("b9", "D:\\my\\llama-server.exe", r#"["GPU"]"#);
    assert_eq!(
        own("D:\\my\\llama-server.exe", &seen).attempts(),
        [(mine.clone(), false), (mine.clone(), true)]
    );
    assert_eq!(own("D:\\my\\llama-server.exe", "{}").attempts(), [(mine, true)]);
    for path in [
        "\\\\host\\share\\llama-server.exe",
        "//host/share/llama-server.exe",
        "\\my\\llama-server.exe",
        "D:llama-server.exe",
        "llama-server.exe",
        "D:\\my\\other.exe",
        "D:\\nowhere\\llama-server.exe",
    ] {
        let files = own(path, "{}");
        assert_eq!(files.find(), refused(NO_ENGINE), "{path}");
        assert!(!files.looked.borrow().iter().any(|p| p.starts_with("\\\\host") || p.starts_with("//host")));
    }
}

#[test]
fn a_server_of_the_user_is_only_used_on_this_pc() {
    let external = |origin: &str| {
        Fake::default().known(&format!(r#"{{"source":"external","external":{origin}}}"#)).find()
    };
    let Ok(Setup::External(origin)) = external(r#"{"origin":"http://127.0.0.1:8210/"}"#) else { panic!() };
    assert_eq!(origin.host, "127.0.0.1:8210");
    let message =
        "elecdex TRANSLATE server is not on this PC: only a server on this PC can be used for translation";
    assert_eq!(external(r#"{"origin":"http://192.168.1.20:8080"}"#), refused(message));
    let message = "elecdex TRANSLATE server address is not usable: ";
    for unusable in ["null", r#"{"origin":"ftp://127.0.0.1"}"#, r#"{"origin":"https://127.0.0.1"}"#] {
        assert!(external(unusable).is_err_and(|e| e.starts_with(message)), "{unusable}");
    }
}

proptest! {
    /// 何が書いてあっても、落ちない。動かすものは、置いてあるものだけ。
    #[test]
    fn whatever_is_written_only_known_files_are_run(
        source in "fetched|own|external|x",
        value in "null|5|\"x\"|\\[\\]|\\{\\}|\\{\"plamo3-2b-q4km\":\\{\"bytes\":64\\}\\}",
        own in "null|\\{\"path\":\"(C:|D:\\\\\\\\my)?\\\\\\\\llama-server.exe\"\\}",
    ) {
        let json = format!(r#"{{"source":"{source}","installed":{value},"own":{own},"devices":{value}}}"#);
        let files = Fake::new().with_program("b1", "cpu").with("D:\\my\\llama-server.exe", "MZ").known(&json);
        if let Ok(Setup::Own(engine)) = files.find() {
            prop_assert!(!engine.attempts.is_empty());
            prop_assert!(engine.attempts.iter().all(|a| files.files.contains_key(&a.program)));
        }
    }
}
