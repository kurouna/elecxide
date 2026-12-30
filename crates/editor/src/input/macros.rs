//! キーボードマクロの記録。

use crate::event::Input;

#[derive(Debug, Default)]
pub(crate) struct Macros {
    recording: Option<Vec<Input>>,
    /// いま打っているキー列が、記録の何番目から始まったか。終える操作そのものを記録から除く。
    sequence_start: usize,
    last: Vec<Input>,
}

impl Macros {
    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    pub fn start(&mut self) {
        (self.recording, self.sequence_start) = (Some(Vec::new()), 0);
    }

    pub fn record(&mut self, input: Input) {
        self.recording.iter_mut().for_each(|r| r.push(input.clone()));
    }

    /// 最後に記録したキーから、新しいキー列が始まる。
    pub fn begin_sequence(&mut self) {
        if let Some(recording) = &self.recording {
            self.sequence_start = recording.len().saturating_sub(1);
        }
    }

    /// キーによらずに始まる操作。記録したキーは、どれもその前のもの。
    pub fn end_sequence(&mut self) {
        self.sequence_start = self.recording.as_ref().map_or(0, Vec::len);
    }

    pub fn sequence_start(&self) -> usize {
        self.sequence_start
    }

    /// 尋ね終わった後も、尋ね始めたキー列の続きとする。
    pub fn resume_sequence(&mut self, start: usize) {
        self.sequence_start = start;
    }

    pub fn finish(&mut self) -> Result<(), String> {
        let mut recorded = self.recording.take().ok_or("Not defining a keyboard macro")?;
        recorded.truncate(self.sequence_start);
        if recorded.is_empty() {
            return Err("Ignoring an empty keyboard macro".into());
        }
        self.last = recorded;
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.recording = None;
    }

    pub fn last(&self) -> &[Input] {
        &self.last
    }
}
