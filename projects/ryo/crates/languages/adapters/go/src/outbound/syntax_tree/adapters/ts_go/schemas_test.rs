//! Exhaustive grammar coverage tests for `tree-sitter-go 0.25.0` symbol and field mappings.

use super::super::schemas::{self, OffsetOverflow};
use super::super::types::{MappedNode, MappedToken, MappedTsField, TsKindId};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::{FieldCode, Offset};
use std::collections::HashSet;
use strum::{EnumCount as _, IntoEnumIterator as _};

type Input = ();
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("all_nodes_tokens_and_fields_map_cleanly"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(Node::COUNT + Token::COUNT + Role::COUNT),
}];

fn subject((): Input) -> Value {
    let lang = super::go_language();
    let tbl = super::build_tables();

    let mut seen_nodes = HashSet::new();
    let mut seen_tokens = HashSet::new();
    for raw_id in 0..lang.node_kind_count() {
        let kind_id = u16::try_from(raw_id).expect("kind id fits u16");
        if !lang.node_kind_is_visible(kind_id) {
            continue;
        }
        let name = lang.node_kind_for_id(kind_id).expect("visible kind name");
        if lang.node_kind_is_named(kind_id) {
            if name == "comment" {
                assert_eq!(tbl.comment_kind_id, TsKindId(kind_id));
                seen_tokens.extend([Token::Comment]);
            } else {
                match tbl.node_by_id[raw_id] {
                    MappedNode::Known(node) => {
                        seen_nodes.extend([node]);
                    }
                    MappedNode::NotNode => panic!("unmapped tree-sitter-go named node: {name}"),
                }
            }
        } else if !name.is_empty() && name != "\0" && name != "\n" {
            match tbl.token_by_id[raw_id] {
                MappedToken::Known(tok) => {
                    seen_tokens.extend([tok]);
                }
                MappedToken::NotToken => panic!("unmapped tree-sitter-go token: {name:?}"),
            }
        } else {
            // Tree-sitter internal NUL end-of-input sentinel.
        }
    }

    assert_eq!(seen_nodes.len(), Node::COUNT);
    assert_eq!(seen_tokens.len(), Token::COUNT);

    for field in Role::iter().skip(1) {
        let code = FieldCode::from(field);
        assert!(
            matches!(
                tbl.ts_field_by_code[usize::from(code.0)],
                MappedTsField::Present(_)
            ),
            "Go field {field:?} missing in tree-sitter-go"
        );
    }

    seen_nodes.len() + seen_tokens.len() + Role::COUNT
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
