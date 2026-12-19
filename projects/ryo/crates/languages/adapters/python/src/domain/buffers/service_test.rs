//! A selected policy runs exactly once and preserves the allocation.

use super::interface::BuffersServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::PointName;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as _;
use ryo_replay::PointProbe;

type Input = Vec<String>;
type Value = Vec<String>;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("reset_removes_previous_file"),
    word: Word::Succeeds,
    input: || vec!["file".to_owned()],
    expect: Expect::Value(Vec::new()),
}];

fn subject(input: Input) -> Value {
    check_reset(
        &super::factory::new(QuietKit, PointName::from("python.reset")),
        input,
        Vec::clear,
    )
}
fn check_reset<P>(policy: &P, input: Input, reset: fn(&mut Input)) -> Value
where
    P: BuffersServicePort,
{
    let capacity = input.capacity();
    let mut worker = P::Storage::from((policy.clone(), input, reset));
    worker.reset_after_file();
    assert_eq!(worker.as_mut().capacity(), capacity);
    worker.as_mut().clone()
}
fn check(service: &impl BuffersServicePort) {
    let result = check_reset(
        service,
        vec!["first".to_owned(), "second".to_owned()],
        |rows| drop(rows.pop()),
    );
    assert_eq!(result, ["first"]);
}
#[test]
fn succeeds() {
    let name = "python.worker.reset";
    let probe = PointProbe::new(name);
    let service = super::factory::new(probe.worker().at_point(name), PointName::from(name));
    probe
        .verify_once(|| check(&service))
        .expect("one measured reset");
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
