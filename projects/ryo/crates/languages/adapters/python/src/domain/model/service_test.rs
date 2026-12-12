//! Unit tests for the `model` concept service.

use super::interface::Model as _;
use super::service::ModelService;
use super::types::{KeyTable, KeyWord, LiteralKind};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Count;

#[derive(Clone, Copy)]
enum Scenario {
    Clear,
    ReleaseIndexPreservesClasses,
    ReleaseTableShrinksOversized,
}

type Input = Scenario;
type Value = usize;
type Failure = ();

/// Case rows checking `ModelService` key-table clearing and oversized buffer release.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("clearing_key_table_empties_classes_and_pending"),
        word: Word::Succeeds,
        input: || Scenario::Clear,
        expect: Expect::Value(0_usize),
    },
    Case {
        name: CaseName("releasing_key_index_preserves_classes_and_shrinks_pending"),
        word: Word::Succeeds,
        input: || Scenario::ReleaseIndexPreservesClasses,
        expect: Expect::Value(100_usize),
    },
    Case {
        name: CaseName("releasing_key_table_empties_and_shrinks_oversized_buffers"),
        word: Word::Succeeds,
        input: || Scenario::ReleaseTableShrinksOversized,
        expect: Expect::Value(0_usize),
    },
];

/// Runs one `ModelService` key-table scenario.
fn subject(input: Input) -> usize {
    match input {
        Scenario::Clear => {
            let mut table: KeyTable<u32, KeyWord> = KeyTable::default();
            table.classes.push(Some(1_u32));
            table
                .pending
                .push(KeyWord::Literal(LiteralKind::Null, None));
            ModelService.clear_key_table(&mut table);
            table.classes.len().saturating_add(table.pending.len())
        }
        Scenario::ReleaseIndexPreservesClasses => {
            let mut table: KeyTable<u32, KeyWord> = KeyTable::default();
            table.classes.resize(100_usize, Some(7_u32));
            table
                .pending
                .resize(2_048_usize, KeyWord::Literal(LiteralKind::Null, None));
            ModelService.release_key_index(&mut table, Count::from(16_usize));
            assert_eq!(table.pending.len(), 0_usize);
            assert!(table.pending.capacity() <= 512_usize);
            table.classes.len()
        }
        Scenario::ReleaseTableShrinksOversized => {
            let mut table: KeyTable<u32, KeyWord> = KeyTable::default();
            table.classes.resize(1_024_usize, Some(7_u32));
            table
                .pending
                .resize(1_024_usize, KeyWord::Literal(LiteralKind::Null, None));
            ModelService.release_key_table(
                &mut table,
                Count::from(64_usize),
                Count::from(32_usize),
            );
            assert!(table.classes.capacity() <= 64_usize);
            assert!(table.pending.capacity() <= 32_usize);
            table.classes.len().saturating_add(table.pending.len())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
