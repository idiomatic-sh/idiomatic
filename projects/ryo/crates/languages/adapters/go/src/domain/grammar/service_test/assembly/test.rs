//! Check the assembly operation with the production service.

use super::super::{GoText, GrammarAssemblyServicePort, Raw};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
type Input = GoText<'static>;
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("empty_stream_discards_reused_nodes"),
    word: Word::Succeeds,
    input: || GoText(""),
    expect: Expect::Value(0),
}];

#[test]
fn succeeds() {
    check(&super::super::super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn subject(input: Input) -> Value {
    let service = super::super::super::factory::new(QuietKit);
    service
        .assemble(input, &mut super::super::tree().nodes, std::iter::empty())
        .nodes
        .len()
}

fn check(service: &impl GrammarAssemblyServicePort) {
    let input = super::super::tree();
    let records = input.nodes.iter().copied().map(|node| Raw {
        first: None,
        last: None,
        next: None,
        previous: None,
        ..node
    });
    assert_eq!(
        service.assemble(
            input.text,
            &mut super::super::super::types::RawNodes::default(),
            records
        ),
        input
    );
}
