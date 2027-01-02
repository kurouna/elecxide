//! 舞台と、撮ったものの書き出し。
//!
//! `frames.bin` は、幅と高さの後に、変わった所だけが並ぶ: 時刻 (ミリ秒)、左、上、幅、高さ、画素。どれも 32 ビット。
//! `timeline.json` は、字幕、打ったキー、全面の札の時刻。

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use platform::stage::{Actor, Picture, Stage};

const TIMELINE: &str = "timeline.json";
const FRAME: Duration = Duration::from_micros(16_667);
/// 1 文字を打つ間。人が打つのに近い速さ。
const TYPING: Duration = Duration::from_millis(45);
/// 英語と日本語の字幕を読み終えるまで、次のものに替えない。
const READING: Duration = Duration::from_millis(3600);
const LIMIT: Duration = Duration::from_secs(30);

pub struct Film {
    size: (usize, usize),
    actor: Actor,
    _stage: Stage,
    begun: Instant,
    out: PathBuf,
    frames: BufWriter<File>,
    last: Vec<u32>,
    count: usize,
    timeline: String,
    /// 今の字幕を出した時。
    said: Option<Instant>,
}

impl Film {
    pub fn start(program: &Path, config: &Path, out: &Path, size: (usize, usize)) -> io::Result<Self> {
        fs::create_dir_all(out)?;
        // 途中で止まったときに、前のものと取り違えない
        _ = fs::remove_file(out.join(TIMELINE));
        let stage = Stage::new("demo")?;
        let mut actor = stage.start(program, &[Path::new("--config-dir"), config], LIMIT)?;
        let (width, height) = (size.0 as i32, size.1 as i32);
        actor.resize(width, height)?;
        let mut frames = BufWriter::new(File::create(out.join("frames.bin"))?);
        for n in [size.0, size.1] {
            frames.write_all(&(n as u32).to_le_bytes())?;
        }
        // 枠の分だけ、中身は小さい
        let inside = settled(&actor)?;
        actor.resize(2 * width - inside.width as i32, 2 * height - inside.height as i32)?;
        let inside = settled(&actor)?;
        if (inside.width, inside.height) != size {
            return Err(io::Error::other(format!("大きさが合わない: {}x{}", inside.width, inside.height)));
        }
        let (last, timeline) = (Vec::new(), String::new());
        let out = out.to_owned();
        Ok(Self {
            size,
            actor,
            _stage: stage,
            begun: Instant::now(),
            out,
            frames,
            last,
            count: 0,
            timeline,
            said: None,
        })
    }

    fn now(&self) -> u32 {
        self.begun.elapsed().as_millis() as u32
    }

    /// 前のものと違う所だけを書く。
    fn shoot(&mut self) -> io::Result<()> {
        let at = self.now();
        let picture = self.actor.picture()?;
        let (width, height) = self.size;
        if self.last.is_empty() {
            self.last = vec![u32::MAX; width * height];
        }
        let rows = || picture.pixels.chunks(width).zip(self.last.chunks(width)).enumerate();
        let changed: Vec<_> = rows().filter(|(_, (new, old))| new != old).collect();
        let (Some((top, _)), Some((bottom, _))) = (changed.first(), changed.last()) else { return Ok(()) };
        let edge = |(_, (new, old)): &(usize, (&[u32], &[u32]))| {
            let mut differ = new.iter().zip(*old).enumerate().filter(|(_, (a, b))| a != b).map(|(x, _)| x);
            let first = differ.next().unwrap_or(0);
            (first, differ.next_back().unwrap_or(first))
        };
        let left = changed.iter().map(|row| edge(row).0).min().unwrap_or(0);
        let right = changed.iter().map(|row| edge(row).1).max().unwrap_or(0);
        for n in [at, left as u32, *top as u32, (right - left + 1) as u32, (bottom - top + 1) as u32] {
            self.frames.write_all(&n.to_le_bytes())?;
        }
        for row in picture.pixels.chunks(width).take(bottom + 1).skip(*top) {
            let bytes: Vec<u8> = row[left..=right].iter().flat_map(|p| p.to_le_bytes()).collect();
            self.frames.write_all(&bytes)?;
        }
        self.last = picture.pixels;
        self.count += 1;
        Ok(())
    }

    /// 見せる間。撮り続ける。
    pub fn wait(&mut self, ms: u64) -> io::Result<()> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            let begun = Instant::now();
            self.shoot()?;
            let next = (begun + FRAME).min(end);
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            if Instant::now() >= end {
                return Ok(());
            }
        }
    }

    /// 撮らずに待つ。動画では、その間が切れて続く。
    pub fn skip(&mut self, time: Duration) -> io::Result<()> {
        std::thread::sleep(time);
        self.begun += time;
        // 飛ばした間は、字幕を読んだ長さに入れない
        self.said = self.said.map(|said| said + time);
        Ok(())
    }

    fn note(&mut self, kind: &str, texts: &[&str]) {
        let at = self.now();
        let texts: Vec<_> = texts.iter().map(|text| format!("{text:?}")).collect();
        let comma = if self.timeline.is_empty() { "" } else { ",\n" };
        _ = write!(
            self.timeline,
            "{comma}{{\"at\":{at},\"kind\":\"{kind}\",\"texts\":[{}]}}",
            texts.join(",")
        );
    }

    /// 帯に出す、英語と日本語の字幕。
    pub fn say(&mut self, english: &str, japanese: &str) -> io::Result<()> {
        self.until_read()?;
        self.note("caption", &[english, japanese]);
        self.said = Some(Instant::now());
        Ok(())
    }

    fn until_read(&mut self) -> io::Result<()> {
        let left = self.said.map_or(Duration::ZERO, |said| READING.saturating_sub(said.elapsed()));
        self.wait(left.as_millis() as u64)
    }

    /// 全面の札。大きい字、英語、日本語。空なら、しまう。
    pub fn card(&mut self, lines: &[&str]) -> io::Result<()> {
        self.until_read()?;
        self.note("card", lines);
        Ok(())
    }

    /// 今の画面の上から `height` 画素を、後で 1 枚の絵に取り出す (`scripts/demo/stills.py`)。
    pub fn still(&mut self, name: &str, height: usize) -> io::Result<()> {
        self.wait(900)?;
        self.note("still", &[name, &height.min(self.size.1).to_string()]);
        self.wait(50)
    }

    /// 空白で区切ったキーを、1 つの打鍵として見せて押す。
    pub fn keys(&mut self, keys: &str) -> io::Result<()> {
        self.note("keys", &[keys]);
        self.actor.press(keys)?;
        self.wait(120)
    }

    /// 本文の 1 点を押して、そこへ跳ぶ。中身の左上から数えた画素。
    pub fn click(&mut self, (x, y): (i16, i16)) -> io::Result<()> {
        self.note("keys", &["click"]);
        self.actor.click(x, y)?;
        self.wait(120)
    }

    /// 見せずに押す。同じキーを続けるときと、支度。
    pub fn quietly(&mut self, keys: &str) -> io::Result<()> {
        self.actor.press(keys)?;
        self.wait(30)
    }

    pub fn write(&mut self, text: &str) -> io::Result<()> {
        for c in text.chars() {
            self.actor.type_text(&c.to_string())?;
            self.wait(TYPING.as_millis() as u64)?;
        }
        Ok(())
    }

    /// `M-x` でコマンドを動かす。
    pub fn command(&mut self, name: &str) -> io::Result<()> {
        self.keys("M-x")?;
        self.write(name)?;
        self.wait(350)?;
        self.keys("Enter")
    }

    /// 答えを 1 つ尋ねるコマンドを動かす。
    pub fn command_with(&mut self, name: &str, answer: &str) -> io::Result<()> {
        self.keys("M-x")?;
        self.write(name)?;
        self.quietly("Enter")?;
        self.write(answer)?;
        self.wait(200)?;
        self.quietly("Enter")
    }

    /// 変わった印が消えるまで戻す。戻しきれなければ、そのまま撮って、人が気付く。
    pub fn undo_all(&mut self, pause: u64) -> io::Result<()> {
        const UNDO_MAX: usize = 100;
        for _ in 0..UNDO_MAX {
            if !self.title().starts_with('●') {
                break;
            }
            self.quietly("C-/")?;
            self.wait(pause)?;
        }
        Ok(())
    }

    pub fn title(&self) -> String {
        self.actor.title()
    }

    /// 題がそうなるまで待つ。待つ間も撮る。
    pub fn until_title(&mut self, part: &str) -> io::Result<()> {
        let begun = Instant::now();
        while !self.actor.title().contains(part) {
            if begun.elapsed() > LIMIT {
                return Err(io::Error::other(format!("{part} にならない: {}", self.actor.title())));
            }
            self.wait(33)?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<()> {
        self.shoot()?;
        self.note("end", &[]);
        self.frames.flush()?;
        fs::write(self.out.join(TIMELINE), format!("[\n{}\n]\n", self.timeline))?;
        println!("{:.1} 秒、{} コマ", self.begun.elapsed().as_secs_f32(), self.count);
        Ok(())
    }
}

/// 描き直しが落ち着いた後の絵。
fn settled(actor: &Actor) -> io::Result<Picture> {
    std::thread::sleep(Duration::from_millis(500));
    actor.picture()
}
