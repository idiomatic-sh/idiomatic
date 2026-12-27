//! Exhaustive vocabulary encoding and overflow contract tests for the pure-Rust flat Go adapter.

use super::super::schemas::{self, OffsetOverflow};
use super::super::types::{DecodedNodeKind, FlatGoNode, OpLookup};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::{FieldCode, Offset};
use strum::{EnumCount as _, IntoEnumIterator as _};

type Input = ();
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("all_nodes_tokens_and_fields_roundtrip_cleanly"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(Node::COUNT + Token::COUNT + Role::COUNT),
}];

fn subject((): Input) -> Value {
    assert_eq!(size_of::<FlatGoNode>(), 20_usize);
    let mut node_count = 0_usize;
    for node in Node::iter() {
        let raw = schemas::encode_node(node);
        assert_eq!(schemas::decode_node(raw), DecodedNodeKind::Known(node));
        node_count += 1_usize;
    }

    let mut token_count = 0_usize;
    for tok in Token::iter() {
        let raw = schemas::encode_op(tok);
        assert_ne!(raw, 0_u8);
        assert_eq!(schemas::decode_op(raw), OpLookup::Present(tok));
        token_count += 1_usize;
    }

    let mut role_count = 0_usize;
    for role in Role::iter() {
        let raw = schemas::encode_role(role);
        assert_eq!(schemas::flat_field_code(raw), FieldCode::from(role));
        role_count += 1_usize;
    }

    node_count + token_count + role_count
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn rejects_unrepresentable_source_len_and_bom_overflow() {
    let max_u32 = usize::try_from(u32::MAX).expect("64-bit usize holds u32::MAX");
    assert_eq!(
        schemas::validate_source_len(max_u32),
        Ok(Offset::from(u32::MAX))
    );
    if let Some(over_max) = max_u32.checked_add(1_usize) {
        assert_eq!(
            schemas::validate_source_len(over_max),
            Err(WalkError::Library)
        );
        assert_eq!(
            schemas::checked_offset(over_max, Offset::from(0_u32)),
            Err(OffsetOverflow)
        );
    }
    assert_eq!(
        schemas::checked_offset(max_u32 - 3_usize, Offset::from(3_u32)),
        Ok(Offset::from(u32::MAX))
    );
    assert_eq!(
        schemas::checked_offset(max_u32 - 2_usize, Offset::from(3_u32)),
        Err(OffsetOverflow)
    );
    assert_eq!(
        schemas::checked_offset(max_u32, Offset::from(1_u32)),
        Err(OffsetOverflow)
    );
}
