//! 元: elecxzy `TranslateService.test.ts` の「自分で起動する」と「環境変数」。

use std::path::PathBuf;

use plamo::elecdex::{Attempt, Engine};
use plamo::{Launch, is_engine_variable};

const KEY: &str = "0123secret";

fn launch(is_cpu_only: bool) -> Launch {
    let attempt = Attempt { program: "C:/e/llama-server.exe".into(), is_cpu_only };
    let engine = Engine { model: "C:/m/a b.gguf".into(), bytes: 1, context: 4096, attempts: Vec::new() };
    engine.launch(&attempt, 8210, KEY)
}

#[test]
fn only_this_pc_can_ask_and_only_with_the_key() {
    let started = launch(false);
    assert_eq!(started.program, PathBuf::from("C:/e/llama-server.exe"));
    let args: Vec<_> = started.args.iter().map(|a| a.to_string_lossy()).collect();
    let expected = "-m|C:/m/a b.gguf|-c|4096|--host|127.0.0.1|--port|8210|--alias|plamo-3-translate|--no-webui|-np|1\
        |--log-colors|off";
    assert_eq!(args.join("|"), expected);
    let expected = [("LLAMA_API_KEY", KEY), ("LLAMA_ARG_LOAD_MODE", "none"), ("LLAMA_ARG_NO_MMAP", "1")];
    assert_eq!(started.env, expected.map(|(name, value)| (name, value.to_owned())));
}

#[test]
fn the_gpu_can_be_left_alone() {
    let args = launch(true).args;
    assert_eq!(args[args.len() - 2..], ["-ngl", "0"]);
}

#[test]
fn the_key_is_not_shown() {
    assert!(!format!("{:?}", launch(false)).contains(KEY));
}

#[test]
fn settings_of_the_user_are_not_passed_on() {
    for name in ["LLAMA_ARG_HOST", "llama_arg_n_gpu_layers", "LLAMA_API_KEY", "Llama_Api_Key_File"] {
        assert!(is_engine_variable(name), "{name}");
    }
    for name in ["PATH", "LLAMA_CACHE", "MY_LLAMA_ARG_HOST", ""] {
        assert!(!is_engine_variable(name), "{name}");
    }
}
