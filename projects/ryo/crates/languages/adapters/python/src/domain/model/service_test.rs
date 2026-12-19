//! Unit tests for the `model` concept service.
use super::interface::ModelServicePort;
use crate::fixtures::contract::QuietKit;

use super::types::{KeyTable, KeyTableState, KeyWord, LiteralKind};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};

#[derive(Clone, Copy)]
enum Scenario {
    Reuse,
    Oversized,
    Staging,
    Refusal,
}
type Input = Scenario;
type Value = usize;
type Failure = ();

/// Case rows checking `ModelService::clear_key_table`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("unrepresentable_class_count_withholds_the_previous_file_and_recovers"),
        word: Word::Succeeds,
        input: || Scenario::Oversized,
        expect: Expect::Value(0_usize),
    },
    Case {
        name: CaseName("oversized_pending_reservation_discards_classes_and_staged_prefix"),
        word: Word::Succeeds,
        input: || Scenario::Staging,
        expect: Expect::Value(0_usize),
    },
    Case {
        name: CaseName("refused_key_table_discards_classes_and_pending_until_reset"),
        word: Word::Succeeds,
        input: || Scenario::Refusal,
        expect: Expect::Value(0_usize),
    },
    Case {
        name: CaseName("clearing_key_table_empties_classes_and_pending"),
        word: Word::Succeeds,
        input: || Scenario::Reuse,
        expect: Expect::Value(0_usize),
    },
];

/// Populates a key table, clears it via `ModelService`, and returns the combined remaining length.
fn subject(service: &impl ModelServicePort, input: Input) -> usize {
    let mut table: KeyTable<u32, KeyWord> = KeyTable::default();
    table.classes.push(Some(1_u32));
    table
        .pending
        .push(KeyWord::Literal(LiteralKind::Null, None));
    if matches!(input, Scenario::Oversized) {
        assert_eq!(
            service.prepare_key_table(&mut table, ryo_language::Count::from(usize::MAX)),
            KeyTableState::Partial
        );
        assert_eq!(table.state, KeyTableState::Partial);
        assert_eq!(table.classes.len(), 0);
        assert_eq!(table.pending.len(), 0);
        assert_eq!(
            service.prepare_key_table(&mut table, ryo_language::Count::from(2_usize)),
            KeyTableState::Whole
        );
        assert_eq!(table.classes, [None, None]);
    }
    if matches!(input, Scenario::Staging) {
        assert_eq!(
            service.reserve_pending(&mut table, ryo_language::Count::from(usize::MAX)),
            KeyTableState::Partial
        );
        assert_eq!(table.state, KeyTableState::Partial);
        assert_eq!(table.classes.len(), 0);
        assert_eq!(table.pending.len(), 0);
    }
    if matches!(input, Scenario::Refusal) {
        service.refuse_key_table(&mut table);
        assert_eq!(table.state, KeyTableState::Partial);
        assert_eq!(table.classes.len(), 0);
        assert_eq!(table.pending.len(), 0);
    }
    service.clear_key_table(&mut table);
    assert_eq!(table.state, KeyTableState::Whole);
    table.classes.len().saturating_add(table.pending.len())
}

fn check(service: impl ModelServicePort) -> impl Fn(Input) -> Result<Value, Failure> {
    move |input| Ok(subject(&service, input))
}
#[test]
fn succeeds() {
    let subject = check(super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}
