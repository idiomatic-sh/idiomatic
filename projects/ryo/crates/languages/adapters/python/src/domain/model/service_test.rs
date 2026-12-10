//! Unit tests for the `model` concept service.

use super::interface::Model as _;
use super::service::ModelService;
use super::types::{KeyTable, KeyWord, LiteralKind};
use crate::cases::{Case, CaseName, Expect, Word, run};

type Input = ();
type Value = usize;
type Failure = ();

/// Case rows checking `ModelService::clear_key_table`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("clearing_key_table_empties_classes_and_pending"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(0_usize),
}];

/// Populates a key table, clears it via `ModelService`, and returns the combined remaining length.
fn subject(_input: Input) -> usize {
    let mut table: KeyTable<u32, KeyWord> = KeyTable::default();
    table.classes.push(Some(1_u32));
    table
        .pending
        .push(KeyWord::Literal(LiteralKind::Null, None));
    ModelService.clear_key_table(&mut table);
    table.classes.len().saturating_add(table.pending.len())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
