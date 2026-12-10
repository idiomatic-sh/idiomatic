//! Unit cases for `KeySlotsService`.

use super::interface::KeySlots as _;
use super::service::KeySlotsService;
use super::types::{Child, ChildKey, KeyDigestKind, KeyProbe, KeySlot, KeyText, NamedKey};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Position;
use std::collections::HashMap;

/// Scenarios exercising `KeySlotsService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Identical key texts produce identical hashes.
    DeterministicHash,
    /// Updating an existing slot preserves the original first-seen position.
    PreservesFirstPosition,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = bool;
/// Infallible unit test.
type Failure = ();

/// Table of `key_slots` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("same_key_text_hashes_deterministically"),
        word: Word::Succeeds,
        input: || Scenario::DeterministicHash,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("replacing_a_slot_preserves_its_first_position"),
        word: Word::Succeeds,
        input: || Scenario::PreservesFirstPosition,
        expect: Expect::Value(true),
    },
];

/// Runs one `key_slots` scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::DeterministicHash => {
            let first = KeySlotsService.hashed(KeyDigestKind::Standard, KeyText("package"));
            let second = KeySlotsService.hashed(KeyDigestKind::Standard, KeyText("package"));
            let other = KeySlotsService.hashed(KeyDigestKind::Standard, KeyText("dependencies"));
            first == second && first != other
        }
        Scenario::PreservesFirstPosition => {
            let mut map: HashMap<ChildKey, NamedKey> = HashMap::new();
            let key = ChildKey {
                owner: Position::from(0_u32),
                key: KeySlotsService.hashed(KeyDigestKind::Standard, KeyText("a")),
                probe: KeyProbe(0),
            };
            let slot = KeySlot { key, child: None };
            let first = Position::from(3_u32);
            let second = Position::from(9_u32);
            KeySlotsService.put(&mut map, slot, first, Child::Table(first));
            KeySlotsService.put(&mut map, slot, second, Child::Value);
            map.get(&key)
                == Some(&NamedKey {
                    at: first,
                    child: Child::Value,
                })
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
