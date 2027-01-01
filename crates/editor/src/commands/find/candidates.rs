//! 検索のための、変換の候補。引いてくれる仕事に頼み、答えを覚える。
//!
//! 引くのは、日本語入力とは別の変換エンジン。入力の途中の文字にも、学習にも触らない。

use std::collections::VecDeque;
use std::path::PathBuf;

use constants::migemo::{MAX_FAILURES, MEMORY};
use migemo::Segment;

use crate::editor::Editor;
use crate::event::{Effect, Order, Reply, Request, Task};
use crate::outside::jobs::Answer;

/// 変換エンジンと、その辞書のあるフォルダ。
type Source = (PathBuf, PathBuf);

#[derive(Debug, Default)]
pub(crate) struct Candidates {
    /// 今の答えを引いた所。
    source: Option<Source>,
    /// 候補を引く仕事。動いていなければ `None`。
    request: Option<Request>,
    /// 答えを待っている読み。
    asked: Option<String>,
    /// 覚えている答え。最後に使ったものが後ろ。
    known: VecDeque<(String, Vec<Segment>)>,
    /// 続けて失敗した回数。
    failures: usize,
    /// 最後に失敗したわけ。
    why: String,
}

impl Candidates {
    /// もう引かないなら、そのわけ。
    fn trouble(&self) -> Option<&str> {
        (self.failures >= MAX_FAILURES).then_some(&*self.why)
    }

    /// 覚えている答え。
    pub(super) fn recall(&mut self, key: &str) -> Option<Vec<Segment>> {
        let at = self.known.iter().position(|(known, _)| known == key)?;
        let entry = self.known.remove(at)?;
        let segments = entry.1.clone();
        self.known.push_back(entry);
        Some(segments)
    }
}

impl Editor {
    /// 変換の候補を、もう引けないわけ。
    pub(crate) fn no_candidates(&self) -> Option<&str> {
        self.features.candidates.trouble()
    }

    /// 候補を引くよう頼む。引けないなら `false`。
    pub(super) fn ask_candidates(&mut self, key: &str) -> bool {
        let settings = self.settings();
        let Some(helper) = settings.mozc_helper_or(self.env.mozc.as_deref()) else { return false };
        let source = (helper, settings.mozc_profile_in(&self.env.config_dir));
        if self.features.candidates.source.as_ref() != Some(&source) {
            self.forget_candidates();
        }
        let candidates = &mut self.features.candidates;
        if candidates.trouble().is_some() {
            return false;
        }
        candidates.source = Some(source.clone());
        if candidates.asked.as_deref() == Some(key) {
            return true;
        }
        candidates.asked = Some(key.to_owned());
        let request = candidates.request.unwrap_or_else(|| {
            let (helper, profile) = source;
            let task = Task::Candidates { helper, profile, home: self.env.config_dir.clone() };
            self.start(task, None, |e, answer, _| e.candidates_answered(answer))
        });
        self.features.candidates.request = Some(request);
        self.effects.push(Effect::Tell(request, Order::Candidates(key.to_owned())));
        true
    }

    /// 辞書か変換エンジンが変わった。前の答えは使わない。
    pub(crate) fn forget_candidates(&mut self) {
        let old = std::mem::take(&mut self.features.candidates);
        if let Some(request) = old.request {
            self.cancel(request);
        }
    }

    fn candidates_answered(&mut self, answer: Answer) {
        let candidates = &mut self.features.candidates;
        match answer.reply {
            Reply::Candidates(key, segments) => {
                candidates.failures = 0;
                candidates.asked.take_if(|asked| *asked == key);
                candidates.known.retain(|(known, _)| *known != key);
                candidates.known.push_back((key.clone(), segments));
                if candidates.known.len() > MEMORY {
                    candidates.known.pop_front();
                }
                self.candidates_arrived(&key);
            }
            Reply::Ended(how) => {
                candidates.request = None;
                let asked = candidates.asked.take();
                if asked.is_some() || how.is_err() {
                    candidates.failures += 1;
                    candidates.why =
                        how.err().unwrap_or_else(|| "it keeps stopping (M-x mozc-restart)".into());
                }
                // 使われないので終わるのと、頼むのが、すれ違ったのかもしれない
                if let Some(asked) = asked {
                    self.candidates_lost(&asked);
                }
            }
            _ => {}
        }
    }
}
