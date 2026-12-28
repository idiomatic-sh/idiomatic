//! Unit tests for pure-Rust Elixir vocabulary mapping, sibling edges, and flat-node size.

use super::schemas;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{OperatorTag, SiblingEdges};
use ryo_parser::{FlatNode, NO_NODE, SiblingPosition};
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator, ElixirTokenKind};

#[derive(Clone, Copy, Debug)]
enum Given {
    OperatorTagMapping,
    FieldAndNodeMapping,
    SiblingEdgeMapping,
    FlatNodeSize,
    InvalidSentinelIndex,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Flag(bool),
    Size(usize),
}

type Input = Given;
type Value = Seen;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("operator_tag_maps_cleanly"),
        word: Word::Succeeds,
        input: || Given::OperatorTagMapping,
        expect: Expect::Value(Seen::Flag(true)),
    },
    Case {
        name: CaseName("field_and_node_map_cleanly"),
        word: Word::Succeeds,
        input: || Given::FieldAndNodeMapping,
        expect: Expect::Value(Seen::Flag(true)),
    },
    Case {
        name: CaseName("sibling_positions_map_cleanly"),
        word: Word::Succeeds,
        input: || Given::SiblingEdgeMapping,
        expect: Expect::Value(Seen::Flag(true)),
    },
    Case {
        name: CaseName("flat_elixir_node_is_16_bytes"),
        word: Word::Succeeds,
        input: || Given::FlatNodeSize,
        expect: Expect::Value(Seen::Size(16_usize)),
    },
    Case {
        name: CaseName("try_node_index_rejects_no_node_sentinel"),
        word: Word::Refuses,
        input: || Given::InvalidSentinelIndex,
        expect: Expect::Error(WalkError::Library),
    },
];

fn subject(input: Given) -> Result<Seen, WalkError> {
    match input {
        Given::OperatorTagMapping => Ok(Seen::Flag(
            schemas::flat_operator_tag(ElixirOperator::Pipe)
                == OperatorTag::Kind(schemas::token_kind_bits(ElixirTokenKind::OpPipe))
                && schemas::flat_operator_tag(ElixirOperator::None) == OperatorTag::Absent
                && schemas::token_from_parser(ElixirTokenKind::OpPipe) == Token::OpPipe,
        )),
        Given::FieldAndNodeMapping => Ok(Seen::Flag(
            schemas::flat_field_code(ElixirField::Operator) == FieldCode::from(Field::Operator)
                && schemas::node_from_kind(ElixirNodeKind::BinaryOperator) == Node::BinaryOperator,
        )),
        Given::SiblingEdgeMapping => Ok(Seen::Flag(
            schemas::flat_sibling_edges(SiblingPosition::Only) == SiblingEdges::Neither
                && schemas::flat_sibling_edges(SiblingPosition::First) == SiblingEdges::NoPrev
                && schemas::flat_sibling_edges(SiblingPosition::Middle) == SiblingEdges::Both
                && schemas::flat_sibling_edges(SiblingPosition::Last) == SiblingEdges::NoNext,
        )),
        Given::FlatNodeSize => Ok(Seen::Size(
            size_of::<FlatNode<ElixirNodeKind, ElixirField>>(),
        )),
        Given::InvalidSentinelIndex => {
            let raw = usize::try_from(NO_NODE).unwrap_or(usize::MAX);
            let idx = schemas::try_node_index(raw)?;
            Ok(Seen::Flag(idx == 0_u32))
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
