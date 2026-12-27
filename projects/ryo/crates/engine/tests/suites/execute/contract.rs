//! External contract checks for `ryo_engine::factory::new`.

use ryo_engine::execute::interface::ExecuteServicePort as _;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::{NameText, SyntaxAcceptance};
use ryo_operators::direct_match::schema::{ExtractPlan, ProfileSink};

#[test]
fn public_engine_factory_delegates_execution_and_profiling() {
    let engine = match crate::composition::engine() {
        Ok(engine) => engine,
        Err(err) => panic!("empty pack failed to compile: {err}"),
    };
    let mut scratch = engine.new_scratch();
    let input = FileInput {
        path: NameText::from("demo.txt"),
        source: ByteSlice::from(b"abc".as_slice()),
    };
    let observed = match engine.execute(&mut scratch, input) {
        Ok(observed) => observed,
        Err(err) => panic!("expected hit execution to succeed: {err}"),
    };
    assert_eq!(observed.hits.len(), 1);

    let mut profile = engine.new_profile();
    let profiled = match engine.execute_profiled(&mut scratch, input, &mut profile) {
        Ok(profiled) => profiled,
        Err(err) => panic!("expected profiled execution to succeed: {err}"),
    };
    assert_eq!(profiled, observed);
    assert_eq!(profile.files_seen.0, 1);

    let mut combined_profile = engine.new_profile();
    let combined = match engine.execute_and_extract(
        &mut scratch,
        ExtractPlan::None,
        input,
        ProfileSink::Profiled(&mut combined_profile),
    ) {
        Ok(outcome) => outcome,
        Err(err) => panic!("expected combined single-session execution to succeed: {err}"),
    };
    assert_eq!(combined.acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(combined.hits, observed.hits);
    assert_eq!(combined_profile.files_seen.0, 1);
}
