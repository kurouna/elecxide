//! 図を、自分の写しを起こして描く。描く道具が落ちても、終わらなくても、編集器は動き続ける。

use std::io::{self, Read, Write};
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::Duration;

use constants::preview::{DIAGRAM_STACK, MAX_PICTURE_BYTES};
use document::{Draw, Fault, Ink, Picture};
use serde_json::{Value, json};
use style::Color;

use super::engines::{ENGINES, Engines};
use super::figures;
use crate::process::control::Control;
use crate::process::gather::{Finish, Limits, gather};

/// 写しに図を描かせる指示。後ろに言葉を書き、図は標準入力から渡す。
pub const DRAW: &str = "--draw-diagram";

/// 写しの終わり方。ほかの番号なら、描く途中で落ちている。
const DRAWN: i32 = 0;
const MISTAKEN: i32 = 1;
const FAILED: i32 = 2;

/// 道具が書体の写しを書き出す先。描くだけの写しには、教えない。どの OS でも、道具が見るのはこの 2 つだけ (`text_metrics.rs`)。
const CACHE_VARIABLES: [&str; 2] = ["XDG_CACHE_HOME", "HOME"];

pub struct Apart<'a> {
    /// 自分の実行ファイル。
    pub program: Option<&'a Path>,
    pub control: &'a Control,
    /// これより長く掛かる図は諦める。
    pub limit: Duration,
}

impl Draw for Apart<'_> {
    fn knows(&self, language: &str) -> bool {
        Engines(ENGINES).knows(language)
    }

    fn draw(&self, language: &str, source: &str, ink: &Ink) -> Result<Picture, Fault> {
        let failed = |reason: &str| Fault::Engine(format!("Cannot draw {language}: {reason}"));
        if let Some(fault) = Engines::refuses(source) {
            return Err(fault);
        }
        let program = self.program.ok_or_else(|| failed("this program was not found"))?;
        let mut command = Command::new(program);
        command.args([DRAW, language]);
        for name in CACHE_VARIABLES {
            command.env_remove(name);
        }
        let limits = Limits {
            time: Some(self.limit),
            bytes: MAX_PICTURE_BYTES,
            ends_when_full: true,
            keeps_children: true,
        };
        let gathered = gather(command, Some(encode(source, ink)), true, &limits, self.control)
            .map_err(|e| failed(&e.to_string()))?;
        let reason = String::from_utf8_lossy(&gathered.output).into_owned();
        match gathered.finish {
            // 外から止められた写しも、1 や 2 で終わる。理由があって終わったものだけを、写しの答えと見なす
            Finish::Exited(Some(MISTAKEN | FAILED)) if reason.trim().is_empty() => {
                Err(failed("the engine stopped"))
            }
            Finish::Exited(Some(DRAWN)) => {
                Picture::read(&gathered.output).ok_or_else(|| failed("the picture was unreadable"))
            }
            Finish::Exited(Some(MISTAKEN)) => Err(Fault::Source(reason)),
            Finish::Exited(Some(FAILED)) => Err(Fault::Engine(reason)),
            Finish::Exited(_) => Err(failed("the engine crashed")),
            Finish::Stopped => Err(failed("stopped")),
            Finish::TimedOut | Finish::TooMuch => {
                Err(Fault::Source(format!("Too complex to draw {language}")))
            }
        }
    }
}

/// 写しの側。標準入力の図を描いて標準出力に書き、終わりの番号を返す。
pub fn serve(language: &str) -> i32 {
    let mut request = String::new();
    if io::stdin().read_to_string(&mut request).is_err() {
        return FAILED;
    }
    let language = language.to_owned();
    // 図は再帰で読まれる。ふつうの図で溢れないだけ、広く取る
    let drawing = thread::Builder::new().stack_size(DIAGRAM_STACK).spawn(move || answer(&language, &request));
    let Ok(Ok((code, output))) = drawing.map(|drawing| drawing.join()) else { return FAILED };
    let mut stdout = io::stdout();
    match stdout.write_all(&output).and_then(|()| stdout.flush()) {
        Ok(()) => code,
        Err(_) => FAILED,
    }
}

fn answer(language: &str, request: &str) -> (i32, Vec<u8>) {
    let Some((source, ink)) = decode(request) else { return (FAILED, b"Cannot read the request".into()) };
    match Engines(ENGINES).draw(language, &source, &ink) {
        Ok(picture) => match figures::load(&picture) {
            Some(bytes) => (DRAWN, bytes),
            None => (FAILED, Vec::new()),
        },
        Err(Fault::Source(reason)) => (MISTAKEN, reason.into()),
        Err(Fault::Engine(reason)) => (FAILED, reason.into()),
    }
}

fn encode(source: &str, ink: &Ink) -> String {
    let Ink { background, foreground, is_dark, font, size } = ink;
    json!([source, background.0, foreground.0, is_dark, font, size]).to_string()
}

fn decode(request: &str) -> Option<(String, Ink)> {
    let value: Value = serde_json::from_str(request).ok()?;
    let color = |n: usize| Some(Color(u32::try_from(value[n].as_u64()?).ok()?));
    let ink = Ink {
        background: color(1)?,
        foreground: color(2)?,
        is_dark: value[3].as_bool()?,
        font: value[4].as_str()?.into(),
        size: value[5].as_f64()? as f32,
    };
    Some((value[0].as_str()?.into(), ink))
}
