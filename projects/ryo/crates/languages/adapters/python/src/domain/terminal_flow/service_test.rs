//! Unit tests for `terminal_flow` outcome algebra and fixed names.
use super::constants::{CONDITIONAL_RETURN, FIXED_NAMES, IMPLICIT, RAISE, RETURN_OR_RAISE};
use super::interface::TerminalFlowServicePort;

use super::types::{Returns, TerminalOutcome};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;

/// Pair of outcomes folded sequentially and across branches.
type Input = (TerminalOutcome, TerminalOutcome);
/// `(and_then, branch, has_return(and_then))`.
type Value = (TerminalOutcome, TerminalOutcome, Returns);
/// Infallible test subject.
type Failure = ();

/// Cases verifying sequential composition, branch join, and fixed names.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("raise_and_return_combine_to_raise_or_return"),
    word: Word::Succeeds,
    input: || (TerminalOutcome::Raise, TerminalOutcome::Return),
    expect: Expect::Value((
        TerminalOutcome::RaiseOrReturn,
        TerminalOutcome::RaiseOrReturn,
        Returns(true),
    )),
}];

/// Evaluates `and_then`, `branch`, and `has_return` while asserting the fixed name list.
fn subject(flow: &impl TerminalFlowServicePort, (left, right): Input) -> Value {
    assert_eq!(
        FIXED_NAMES,
        &[IMPLICIT, RAISE, RETURN_OR_RAISE, CONDITIONAL_RETURN].map(ryo_language::NameText::from)
    );

    let seq = flow.and_then(left, right);
    let br = flow.branch(left, right);
    (seq, br, flow.has_return(seq))
}

fn check(service: impl TerminalFlowServicePort) -> impl Fn(Input) -> Result<Value, Failure> {
    move |input| Ok(subject(&service, input))
}
#[test]
fn succeeds() {
    let subject = check(super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}
