//! Unit tests for `domain::syntax`: kind bit round-tripping, unique kind names, and vocabulary shape.

use super::interface::SyntaxServicePort;
use super::types;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::NameText;
use std::collections::BTreeSet;
use strum::EnumCount as _;

type Input = ();
type Value = String;
type Failure = ();

/// Case rows verifying every syntax kind round-trips its bits and has a unique non-empty name.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("every_syntax_kind_round_trips_bits_and_has_unique_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(String::new()),
}];

/// Checks every syntax kind's bit round-trip and name uniqueness.
fn subject((): Input) -> Value {
    let mut seen_names = BTreeSet::new();
    let mut seen_bits = BTreeSet::new();
    for kind in types::kinds() {
        let bits = types::kind_bits(kind);
        if types::kind_of(bits) != Ok(kind) {
            return format!("kind {kind:?} did not round-trip bits {bits:?}");
        }
        let name = <&str>::from(types::kind_name(kind));
        if name.is_empty() {
            return format!("kind {kind:?} had empty name");
        }
        if !seen_names.insert(name) {
            return format!("duplicate kind name `{name}`");
        }
        if !seen_bits.insert(u16::from(bits)) {
            return format!("duplicate kind bits for {kind:?}");
        }
    }
    if seen_names.is_empty() {
        return "syntax must declare at least one kind".to_owned();
    }
    String::new()
}

/// Verifies the shared syntax vocabulary contract on `service`.
fn check(service: &impl SyntaxServicePort) {
    let vocab = service.vocabulary();
    assert_eq!(vocab.roots, vec![NameText::from("module")]);
    assert_eq!(usize::from(vocab.node_kinds), Node::COUNT);
    assert_eq!(
        vocab.kinds.0.len(),
        Node::COUNT + Token::COUNT + Extra::COUNT
    );
    assert_eq!(vocab.fields.0.len(), Field::COUNT);
    assert_ne!(vocab.fixed.0.len(), 0);
    assert_ne!(vocab.grammar.len(), 0);
}

#[test]
fn succeeds() {
    let labels = crate::domain::labels::factory::new(QuietKit);
    let service = super::factory::new(QuietKit, labels);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
