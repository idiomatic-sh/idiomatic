//! Check the spans operation with the production service.

use super::super::{ByteIndex, GrammarSpanServicePort, Index};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
type Input = Index;
type Value = (ByteIndex, ByteIndex);
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("empty_label_ends_at_next_statement"),
    word: Word::Succeeds,
    input: || Index(1),
    expect: Expect::Value((ByteIndex(0), ByteIndex(20))),
}];

#[test]
fn succeeds() {
    check(&super::super::super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn subject(input: Input) -> Value {
    let service = super::super::super::factory::new(QuietKit);
    let input_tree = super::super::tree();
    (
        service.start(&input_tree, input),
        service.ending(&input_tree, input),
    )
}

fn check(service: &impl GrammarSpanServicePort) {
    let input = super::super::tree();
    assert_eq!(service.start(&input, Index(4)), ByteIndex(3));
    assert_eq!(service.ending(&input, Index(5)), ByteIndex(30));
}
