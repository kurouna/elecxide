//! カーソルの演出 9 種。どれも、同じ 1 つのファイルの中で、打って、跳ぶ。

use std::io;

use super::Reel;
use crate::film::Film;

pub(super) const REEL: Reel = Reel {
    name: "cursor",
    opening: ["elecxide", "Nine effects for your cursor", "カーソルの演出、9 種"],
    font_size: 23,
    needs_log: false,
    setup: |f| {
        super::open_night(f)?;
        f.click(PLACES[0])
    },
    scenes: &[
        ("light", |f| show(f, &LIGHT)),
        ("cyber", |f| show(f, &CYBER)),
        ("prism", |f| show(f, &PRISM)),
        ("sigil", |f| show(f, &SIGIL)),
        ("flame", |f| show(f, &FLAME)),
        ("phantom", |f| show(f, &PHANTOM)),
        ("slime", |f| show(f, &SLIME)),
        ("quantum", |f| show(f, &QUANTUM)),
        ("kawaii", |f| show(f, &KAWAII)),
    ],
};

struct Act {
    keys: &'static str,
    english: &'static str,
    japanese: &'static str,
    /// 行の終わりに書き足すもの。
    note: &'static str,
    /// 跳んでから、見終わるまで。
    hold: u64,
}

const LIGHT: Act = Act {
    keys: "C-c 1",
    english: "Light Particle: a comet, and stars where it lands",
    japanese: "Light Particle — 彗星が飛び、着いた所で星が散る",
    note: " // make a wish",
    hold: 1000,
};

const CYBER: Act = Act {
    keys: "C-c 2",
    english: "Cyber Trace: lightning, and the lines of a circuit",
    japanese: "Cyber Trace — 枝分かれする稲妻と、基板の配線",
    note: " // zap",
    hold: 1000,
};

const PRISM: Act = Act {
    keys: "C-c 3",
    english: "Prismatic Nova: a crystal turns light into a rainbow",
    japanese: "Prismatic Nova — 回る結晶が、光を虹に分ける",
    note: " // every color",
    hold: 1200,
};

const SIGIL: Act = Act {
    keys: "C-c 4",
    english: "Arcane Sigil: a magic circle draws itself and rises",
    japanese: "Arcane Sigil — 魔法陣が描かれ、起き上がる",
    note: " // abracadabra",
    hold: 1500,
};

const FLAME: Act = Act {
    keys: "C-c 5",
    english: "Inferno Flame: fire runs along your path",
    japanese: "Inferno Flame — 通り道に、火が走る",
    note: " // too hot",
    hold: 1200,
};

const PHANTOM: Act = Act {
    keys: "C-c 6",
    english: "Phantom Merge: three ghosts spiral into one",
    japanese: "Phantom Merge — 3 色の残像が、渦を巻いて重なる",
    note: " // boo",
    hold: 1200,
};

const SLIME: Act = Act {
    keys: "C-c 7",
    english: "Rubber Slime: it stretches, tears and melts together",
    japanese: "Rubber Slime — 伸びて、ちぎれて、また溶け合う",
    note: " // squish",
    hold: 1200,
};

const QUANTUM: Act = Act {
    keys: "C-c 8",
    english: "Quantum Tunnel: through the wave, into an orbit",
    japanese: "Quantum Tunnel — 波を抜けて、原子の軌道へ",
    note: " // or maybe not",
    hold: 1200,
};

const KAWAII: Act = Act {
    keys: "C-c 9",
    english: "Kawaii Shower: a rainbow, hearts and stars",
    japanese: "Kawaii Shower — 虹が架かり、ハートと星が弾む",
    note: " // so cute",
    hold: 1500,
};

/// 跳ぶ先。画面の倍率が 100% のときの画素。どれも画面の縁から離れていて、広がるものが切れない。初めのものは、行の終わり。
const PLACES: [(i16, i16); 3] = [(1000, 293), (420, 121), (520, 431)];

fn show(f: &mut Film, act: &Act) -> io::Result<()> {
    let [end, others @ ..] = PLACES;
    // 支度の間は、前の演出を見せない
    f.quietly("C-c 0")?;
    while f.title().starts_with('●') {
        f.quietly("C-/")?;
    }
    f.quietly("C-e")?;
    f.say(act.english, act.japanese)?;
    f.keys(act.keys)?;
    f.wait(300)?;
    f.write(act.note)?;
    f.wait(500)?;
    for place in others.into_iter().chain([end]) {
        f.click(place)?;
        f.wait(act.hold)?;
    }
    Ok(())
}
