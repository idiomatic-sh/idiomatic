//! Unit cases for `KeySlotsService`.
use super::interface::KeySlotsServicePort;
use super::types::{
    Child, ChildKey, ChildKeyMap, KeyDigestKind, KeyId, KeyProbe, KeySlot, KeyText, NamedKey,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::Position;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

/// Scenarios exercising `KeySlotsService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Identical key texts produce identical hashes.
    DeterministicHash,
    /// Updating an existing slot preserves the original first-seen position.
    PreservesFirstPosition,
    /// A populated index is reset for reuse.
    ClearsSlots,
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
        name: CaseName("clears_all_keys_without_releasing_capacity"),
        word: Word::Succeeds,
        input: || Scenario::ClearsSlots,
        expect: Expect::Value(true),
    },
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
    let slots = super::factory::new(QuietKit);
    match scenario {
        Scenario::ClearsSlots => {
            let mut map = ChildKeyMap::default();
            for index in 1_u32..=3 {
                let part = Position::from(index);
                let key = ChildKey {
                    owner: part,
                    key: slots.hashed(KeyDigestKind::Standard, KeyText("child")),
                    probe: KeyProbe(0),
                };
                slots.put(&mut map, KeySlot { key, child: None }, part, Child::Value);
            }
            assert_eq!(map.len(), 3);
            let before = map.capacity();
            slots.clear(&mut map);
            map.is_empty() && map.capacity() == before
        }
        Scenario::DeterministicHash => {
            let first = slots.hashed(KeyDigestKind::Standard, KeyText("package"));
            let second = slots.hashed(KeyDigestKind::Standard, KeyText("package"));
            let other = slots.hashed(KeyDigestKind::Standard, KeyText("dependencies"));
            first == second && first != other
        }
        Scenario::PreservesFirstPosition => {
            let mut map = ChildKeyMap::default();
            let key = ChildKey {
                owner: Position::from(0_u32),
                key: slots.hashed(KeyDigestKind::Standard, KeyText("a")),
                probe: KeyProbe(0),
            };
            let slot = KeySlot { key, child: None };
            let first = Position::from(3_u32);
            let second = Position::from(9_u32);
            slots.put(&mut map, slot, first, Child::Table(first));
            slots.put(&mut map, slot, second, Child::Value);
            map.get(&key)
                == Some(&NamedKey {
                    at: first,
                    child: Child::Value,
                })
        }
    }
}

/// Compute the map key independently using the standard library.
fn standard_hash(text: &str) -> KeyId {
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    KeyId(hash.finish())
}

/// Standard hashes match Rust text hashing. Rebinding retains the first position.
fn check(service: &impl KeySlotsServicePort) {
    let id = standard_hash("server");
    assert_eq!(
        service.hashed(KeyDigestKind::Standard, KeyText("server")),
        id
    );
    let first = Position::from(3_u32);
    let key = ChildKey {
        owner: Position::from(2_u32),
        key: id,
        probe: KeyProbe(0),
    };
    let mut map = ChildKeyMap(HashMap::from([(
        key,
        NamedKey {
            at: first,
            child: Child::Table(first),
        },
    )]));
    let expected = ChildKeyMap(HashMap::from([(
        key,
        NamedKey {
            at: first,
            child: Child::Value,
        },
    )]));
    let slot = KeySlot { key, child: None };
    let replacement = Position::from(8_u32);
    assert_ne!(map, expected);
    service.put(&mut map, slot, replacement, Child::Value);
    assert_eq!(map, expected);
    let empty = ChildKeyMap::default();
    assert_ne!(map, empty);
    service.clear(&mut map);
    assert_eq!(map, empty);
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
