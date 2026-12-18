//! The `judge` port's fake runs the port's contract.
use super::super::super::interface::JudgeOutboundPort as _;
use super::JudgeFake;
use ryo_plan::lower::errors::PlanError;
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::query_tokens::types::{StepIdentified, StepName, StepSpelling};
use std::panic::AssertUnwindSafe;

#[test]
fn passes_contract() {
    crate::outbound::judge::fixtures::contract::check(&JudgeFake::in_memory());
}

#[test]
fn in_memory_reports_missing_emit_and_exhausted_script_panics() {
    let mut missing_emit = super::sample_checked_query();
    missing_emit.root.emit.step = StepName(
        StepSpelling::from(String::new()),
        StepIdentified::Unassigned,
    );
    let verdict = JudgeFake::in_memory().judge(&missing_emit, &KindVocabularies(Vec::new()));
    assert!(
        matches!(verdict, Err(PlanError::MissingEmit)),
        "empty emit step in JudgeFake::in_memory must yield PlanError::MissingEmit, got {verdict:?}"
    );

    let exhausted_fake = JudgeFake::scripted(None, Vec::new()).into_fake();
    let checked = super::sample_checked_query();
    let panicked = std::panic::catch_unwind(AssertUnwindSafe(|| {
        drop(exhausted_fake.judge(&checked, &KindVocabularies(Vec::new())));
    }));
    let panic_payload = panicked.expect_err("exhausted JudgeFake::scripted must panic loudly");
    assert!(
        panic_payload.downcast_ref::<&str>().is_some()
            || panic_payload.downcast_ref::<String>().is_some(),
        "exhausted JudgeFake::scripted panic must carry a message"
    );
}
