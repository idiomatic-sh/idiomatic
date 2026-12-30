//! External contract checks for `ryo_engine::factory::new`.

use ryo_engine::execute::interface::ExecuteServicePort as _;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::{NameText, SyntaxAcceptance};

#[test]
fn public_engine_factory_delegates_execution_and_profiling() {
    let mut engine = match crate::composition::engine() {
        Ok(engine) => engine,
        Err(err) => panic!("empty pack failed to compile: {err}"),
    };
    let input = FileInput {
        path: NameText::from("demo.txt"),
        source: ByteSlice::from(b"abc".as_slice()),
    };
    let observed = match crate::composition::run_quiet(&mut engine, input) {
        Ok(observed) => observed,
        Err(err) => panic!("expected hit execution to succeed: {err}"),
    };
    assert_eq!(observed.hits.len(), 1);

    let mut combined_profile = engine.new_profile();
    let combined = match crate::composition::run_profiled(&mut engine, input, &mut combined_profile)
    {
        Ok(outcome) => outcome,
        Err(err) => panic!("expected combined single-session execution to succeed: {err}"),
    };
    assert_eq!(combined.acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(combined.hits, observed.hits);
    assert_eq!(combined_profile.files_seen.0, 1);
}
