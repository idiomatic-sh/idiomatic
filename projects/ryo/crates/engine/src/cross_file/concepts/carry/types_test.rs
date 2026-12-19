//! Unit tests for `IntakeState`, `SeedPrefix`, and `TransferSeed`.
use super::types::{IntakeState, SeedPrefix, TransferSeed};
use crate::answers::types::AbsentWord;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};

#[test]
fn intake_state_variants_remain_distinct() {
    assert_eq!(IntakeState::Open, IntakeState::Open);
    assert_ne!(IntakeState::Open, IntakeState::Finalized);
}

#[test]
fn seed_prefix_and_transfer_seed_retain_borrowed_dictionary_and_absent_policy() {
    let prefix = FrozenDictionary::default();
    let empty = SeedPrefix::Empty;
    assert!(matches!(empty, SeedPrefix::Empty));

    let seeded = SeedPrefix::Program(&prefix);
    assert!(matches!(seeded, SeedPrefix::Program(dict) if core::ptr::eq(dict, &raw const prefix)));

    let absent = AbsentWord::Known(TextId::from(7_u32));
    let transfer = TransferSeed(&prefix, absent);
    assert!(core::ptr::eq(transfer.0, &raw const prefix));
    assert_eq!(transfer.1, absent);
}
