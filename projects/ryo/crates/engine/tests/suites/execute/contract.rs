//! External contract checks for `ryo_engine::factory::new`.

use ryo_engine::execute::interface::ExecuteServicePort as _;
use ryo_engine::execute::types::FileInput;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;

#[test]
fn public_engine_factory_delegates_execution_and_profiling() {
    let mut engine = crate::composition::engine();
    let input = FileInput {
        path: NameText::from("demo.txt"),
        source: ByteSlice::from(b"abc".as_slice()),
    };
    let observed = match engine.execute(input) {
        Ok(observed) => observed,
        Err(err) => panic!("expected hit execution to succeed: {err}"),
    };
    assert_eq!(observed.hits.len(), 1);

    let mut profile = engine.new_profile();
    let profiled = match engine.execute_profiled(input, &mut profile) {
        Ok(profiled) => profiled,
        Err(err) => panic!("expected profiled execution to succeed: {err}"),
    };
    assert_eq!(profiled, observed);
    assert_eq!(profile.files_seen.0, 1);
}
