//! Unit tests for `ts_tree::schemas` flat-node layout, field encoding, and span helpers.

use super::super::schemas;
use crate::cases::{self, Case, CaseName, Expect, Word};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use ryo_parser::{FlatNode, NodeIndex, SiblingPosition, SourceOffset, SourceSpan};
use ryo_parser_haskell::{HaskellField, HaskellNodeKind};

#[derive(Clone, Copy, Debug)]
enum Given {
    FlatNodeSize,
    FlatSpan,
    OperatorFieldRoundtrip,
    LeafClassification,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Size(usize),
    Span(ByteSpan),
    FieldCode(FieldCode),
    LeafPair(Flag, Flag),
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("flat_haskell_node_is_exactly_16_bytes"),
        word: Word::Succeeds,
        input: || Given::FlatNodeSize,
        expect: Expect::Value(Seen::Size(16_usize)),
    },
    Case {
        name: CaseName("flat_span_projects_exact_byte_range"),
        word: Word::Succeeds,
        input: || Given::FlatSpan,
        expect: Expect::Value(Seen::Span(ByteSpan {
            start: Offset(4_u32),
            end: Offset(9_u32),
        })),
    },
    Case {
        name: CaseName("field_code_roundtrips_operator_field"),
        word: Word::Succeeds,
        input: || Given::OperatorFieldRoundtrip,
        expect: Expect::Value(Seen::FieldCode(FieldCode(57_u16))),
    },
    Case {
        name: CaseName("leaf_classification_distinguishes_variable_and_apply"),
        word: Word::Succeeds,
        input: || Given::LeafClassification,
        expect: Expect::Value(Seen::LeafPair(Flag::Raised, Flag::Lowered)),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::FlatNodeSize => Seen::Size(size_of::<FlatNode<HaskellNodeKind, HaskellField>>()),
        Given::FlatSpan => Seen::Span(schemas::flat_span(FlatNode::new(
            HaskellNodeKind::Variable,
            HaskellField::None,
            SourceSpan::new(SourceOffset::from(4_u32), SourceOffset::from(9_u32)),
            NodeIndex::try_from(1_u32).unwrap_or(NodeIndex::ROOT),
            SiblingPosition::Only,
        ))),
        Given::OperatorFieldRoundtrip => {
            Seen::FieldCode(schemas::flat_field_code(HaskellField::Operator))
        }
        Given::LeafClassification => Seen::LeafPair(
            schemas::flat_is_leaf(HaskellNodeKind::Variable),
            schemas::flat_is_leaf(HaskellNodeKind::Apply),
        ),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
