//! Start with nonempty host and parser data to make reset observable.
use super::interface::BuffersServicePort;
use super::types::TypeScriptBuffers;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};

use crate::fixtures::contract::QuietKit;
use ryo_language::Offset;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as _;
type Input = usize;
type Value = bool;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("host_and_parser_data_cleared"),
        word: Word::Succeeds,
        input: || 31,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("oversized_host_text_released"),
        word: Word::Succeeds,
        input: || 32768,
        expect: Expect::Value(true),
    },
];
fn subject<Q>(policy: Q, len: usize) -> bool
where
    Q: BuffersServicePort,
{
    let mut initial = TypeScriptBuffers::<Vec<u8>>::default();
    initial.script.0.resize(len, 1);
    initial.parser.projection.push(1);
    initial.parser.walk.sibling_starts.push(Offset::from(1));
    let release: fn(&mut Vec<u8>) = Vec::clear;
    let mut worker = Q::Storage::from((policy, initial, release));
    worker.reset_after_file();
    let state = worker.as_mut();
    state.script.0.is_empty()
        && state.script.0.capacity() <= 16384
        && state.parser.projection.is_empty()
        && state.parser.walk.sibling_starts.is_empty()
}
#[test]
fn succeeds() {
    let policy = super::factory::new(QuietKit);
    check(policy.clone());
    cases::run(CASES, Word::Succeeds, |len| {
        Ok(subject(policy.clone(), len))
    });
}
fn check(policy: impl BuffersServicePort) {
    assert!(subject(policy, 17));
}
