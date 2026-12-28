//! Unit tests for `ts_yaml::schemas` flat-node mapping and sibling-edge conversion.

use super::super::schemas;
use crate::cases::{self, Case, CaseName, Expect, Word};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag, Offset};
use ryo_parser::SiblingPosition;
use ryo_parser_yaml::{YamlField, YamlNodeKind};

#[derive(Clone, Copy, Debug)]
enum Given {
    SiblingEdgesMapped,
    FieldCodesMapped,
    LeafClassification,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Mapped(bool),
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("sibling_positions_map_to_edges"),
        word: Word::Succeeds,
        input: || Given::SiblingEdgesMapped,
        expect: Expect::Value(Seen::Mapped(true)),
    },
    Case {
        name: CaseName("flat_field_codes_bind_key_and_value"),
        word: Word::Succeeds,
        input: || Given::FieldCodesMapped,
        expect: Expect::Value(Seen::Mapped(true)),
    },
    Case {
        name: CaseName("leaf_classification_matches_grammar"),
        word: Word::Succeeds,
        input: || Given::LeafClassification,
        expect: Expect::Value(Seen::Mapped(true)),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::SiblingEdgesMapped => Seen::Mapped(
            schemas::sibling_position_to_edges(SiblingPosition::Only) == SiblingEdges::Neither
                && schemas::sibling_position_to_edges(SiblingPosition::First)
                    == SiblingEdges::NoPrev
                && schemas::sibling_position_to_edges(SiblingPosition::Middle)
                    == SiblingEdges::Both
                && schemas::sibling_position_to_edges(SiblingPosition::Last)
                    == SiblingEdges::NoNext,
        ),
        Given::FieldCodesMapped => Seen::Mapped(
            schemas::flat_field_code(YamlField::None) == FieldCode::NO_FIELD
                && schemas::flat_field_code(YamlField::Key) != FieldCode::NO_FIELD
                && schemas::flat_field_code(YamlField::Value) != FieldCode::NO_FIELD
                && schemas::flat_field_code(YamlField::Key)
                    != schemas::flat_field_code(YamlField::Value),
        ),
        Given::LeafClassification => Seen::Mapped(
            schemas::flat_is_leaf(YamlNodeKind::StringScalar) == Flag::Raised
                && schemas::flat_is_leaf(YamlNodeKind::BlockScalar) == Flag::Raised
                && schemas::flat_is_leaf(YamlNodeKind::BlockMapping) == Flag::Lowered
                && schemas::flat_is_leaf(YamlNodeKind::DoubleQuoteScalar) == Flag::Lowered,
        ),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn rejects_unrepresentable_source_len() {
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
    }
}
