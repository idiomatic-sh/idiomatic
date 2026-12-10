//! Retain all seven cyclic queue traces, including multiplicity and pop order.
#![cfg(test)]
const SOURCE: &str = "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/graphs/worklist/cycles/test.rs";
#[test]
fn succeeds() {
    super::super::test::check(
        SOURCE,
        include_str!("../../../../../../tests/fixtures/run/worklist-cycles.capture"),
        7,
        false,
    );
}
