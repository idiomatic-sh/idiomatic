//! Unit tests for `terminal_flow` outcome algebra and fixed names.
use super::constants::{CONDITIONAL_RETURN, FIXED_NAMES, IMPLICIT, RAISE, RETURN_OR_RAISE};
use super::interface::TerminalFlow as _;
use super::service::TerminalFlowService;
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
fn subject((left, right): Input) -> Value {
    assert_eq!(
        FIXED_NAMES,
        &[IMPLICIT, RAISE, RETURN_OR_RAISE, CONDITIONAL_RETURN].map(ryo_language::NameText::from)
    );
    let flow = TerminalFlowService::new(&QuietKit);
    let seq = flow.and_then(left, right);
    let br = flow.branch(left, right);
    (seq, br, flow.has_return(seq))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
