//! AI のエージェントとの会話。どの会社の LLM で、どうつながっているかは知らない。
//!
//! ```text
//! 編集器 ──Order──▶ つなぎ役 (Driver) ──▶ エージェント
//! 編集器 ◀─Event──  つなぎ役 (Driver) ◀──
//! ```
//!
//! 編集器とつなぎ役は、`Event` と `Order` だけでやり取りする。新しいつなぎ方を足すときは、`Driver` を 1 つ書けばよく、
//! 編集器は変わらない。会社やモデルごとの違いは、名前と選べる値 (`Knob`) としてだけ見える。

mod changes;
mod driver;
mod event;
mod page;
mod preset;
mod press;
mod talk;
mod visible;

pub use changes::Change;
pub use driver::{Act, Driver};
pub use event::{
    Answer, AnswerKind, Choice, Event, Knob, Later, Opening, Order, Past, Place, Question, Rest, Role,
    Speaker, Step, StepState, ToolChange, ToolContent, ToolKind, ToolState,
};
pub use page::{document, names_in, one_line, question_name};
pub use preset::{Connection, PRESETS, Preset, sign_in_line};
pub use press::Press;
pub use talk::{Entry, Queued, State, Talk, Tool};
pub use visible::visible;
