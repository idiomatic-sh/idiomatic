//! Check the assembly operation with the production service.

use super::super::{GoText, GrammarAssemblyServicePort, Index, Raw, tree};
use crate::cases::{Case, CaseName, Expect, Word, run};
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
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn subject(input: Input) -> Value {
    let service = super::super::super::factory::new(QuietKit);
    service
        .assemble(input, &mut tree().nodes, std::iter::empty())
        .nodes
        .len()
}

fn check(service: &impl GrammarAssemblyServicePort) {
    let input = tree();
    let records = input
        .nodes
        .iter()
        .copied()
        .enumerate()
        .map(|(position, node)| {
            (
                Index(u32::try_from(position).unwrap_or(u32::MAX)),
                Raw {
                    first: None,
                    last: None,
                    next: None,
                    previous: None,
                    ..node
                },
            )
        });
    assert_eq!(
        service.assemble(input.text, &mut Vec::new(), records),
        input
    );
}
