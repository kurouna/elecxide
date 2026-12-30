mod agents;
mod interactive;
mod once;

use editor::{Buffer, Effect, Reply, Request, RunRequest, Task};
use shell::{End, Ran};
use testkit::Harness;

/// まだ返事をしていない、いちばん新しい実行。
fn asked(h: &Harness) -> (Request, RunRequest) {
    let run = h.effects.iter().rev().find_map(|effect| match effect {
        Effect::Start(request, Task::Run(run)) => Some((*request, run.clone())),
        _ => None,
    });
    run.expect("nothing was run")
}

fn count(h: &Harness) -> usize {
    h.effects.iter().filter(|e| matches!(e, Effect::Start(_, Task::Run(_)))).count()
}

fn is_canceled(h: &Harness, request: Request) -> bool {
    h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == request))
}

fn ran(output: &str, end: End) -> Ran {
    Ran { output: output.into(), errors: String::new(), end, is_cut: false }
}

/// 頼んだ実行が、`ran` で終わった。
fn finish(h: &mut Harness, ran: Ran) {
    let request = asked(h).0;
    h.answer_to(request, Reply::Ran(Ok(ran)), true);
}

fn fine(h: &mut Harness, output: &str) {
    finish(h, ran(output, End::Exited(Some(0))));
}

/// 名前のバッファの本文と言語。
fn output<'h>(h: &'h Harness, name: &str) -> Option<&'h Buffer> {
    h.editor.buffers().find(|(_, buffer)| buffer.name == name).map(|(_, buffer)| buffer)
}

fn buffer(h: &Harness, name: &str) -> Option<String> {
    output(h, name).map(|b| b.text().to_string())
}
