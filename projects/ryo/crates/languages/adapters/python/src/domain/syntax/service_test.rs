//! Unit tests for `domain::syntax`: kind bit round-tripping and unique kind names.

use super::service::category_of;
use super::types::{kind_bits, kind_name, kind_of, kinds};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Category;
use crate::domain::syntax::types::Kind;
use std::collections::BTreeSet;

/// Test question for the `syntax` domain service.
type Input = ();
/// Empty diagnostic string on pass.
type Value = String;
/// Infallible test subject.
type Failure = ();

/// Case rows verifying every syntax kind round-trips its bits and has a unique non-empty name.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("every_syntax_kind_round_trips_bits_and_has_unique_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(String::new()),
}];

/// Checks every syntax kind's bit round-trip and name uniqueness.
fn subject(_input: Input) -> Value {
    let mut seen_names = BTreeSet::new();
    let mut seen_bits = BTreeSet::new();
    for kind in kinds() {
        let bits = kind_bits(kind);
        if kind_of(bits) != kind {
            return format!("kind {kind:?} did not round-trip bits {bits:?}");
        }
        let name = <&str>::from(kind_name(kind));
        if name.is_empty() {
            return format!("kind {kind:?} had empty name");
        }
        if !seen_names.insert(name) {
            return format!("duplicate kind name `{name}`");
        }
        if !seen_bits.insert(u16::from(bits)) {
            return format!("duplicate kind bits for {kind:?}");
        }
        if matches!(kind, Kind::Token(_) | Kind::Extra(_)) && category_of(kind) != Category::Other {
            return format!("non-node kind {kind:?} had non-Other category");
        }
    }
    if seen_names.is_empty() {
        return "syntax must declare at least one kind".to_owned();
    }
    String::new()
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
