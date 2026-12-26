//! Verify TypeScript grammar vocabulary construction through `SyntaxServicePort`.

use super::interface::SyntaxServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::fixtures::contract::QuietKit;
use strum::EnumCount as _;

type Input = ();
type Value = (usize, usize);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("vocabulary_publishes_nodes_and_fields"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((Node::COUNT, Field::COUNT)),
}];

fn check(service: &impl SyntaxServicePort) {
    let vocab = service.vocabulary();
    assert_ne!(vocab.grammar.len(), 0);
    assert_ne!(vocab.fixed.0.len(), 0);
    assert_eq!(usize::from(vocab.node_kinds), Node::COUNT);
    assert_eq!(vocab.fields.0.len(), Field::COUNT);
}

fn subject((): Input) -> Value {
    let fields = crate::domain::fields::factory::new(QuietKit);
    let syntax = super::factory::new(QuietKit, fields);
    let vocab = syntax.vocabulary();
    (usize::from(vocab.node_kinds), vocab.fields.0.len())
}

#[test]
fn succeeds() {
    let fields = crate::domain::fields::factory::new(QuietKit);
    check(&super::factory::new(QuietKit, fields));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
