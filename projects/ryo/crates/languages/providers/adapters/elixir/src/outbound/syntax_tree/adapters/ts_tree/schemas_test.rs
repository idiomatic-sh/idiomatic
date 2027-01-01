//! Unit tests for pure-Rust Elixir vocabulary mapping, sibling edges, and flat-node size.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{OperatorTag, SiblingEdges};
use ryo_parser::tree::errors::SiblingPosition;
use ryo_parser::tree::schema::NO_NODE;
use ryo_parser::tree::types::FlatNode;
use ryo_parser_elixir::{Field as ParserField, NodeKind, Operator, Token as ParserToken};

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
            super::flat_operator_tag(Operator::Pipe)
                == OperatorTag::Kind(super::token_kind_bits(ParserToken::OpPipe))
                && super::flat_operator_tag(Operator::None) == OperatorTag::Absent
                && super::token_from_parser(ParserToken::OpPipe) == Token::OpPipe,
        )),
        Given::FieldAndNodeMapping => Ok(Seen::Flag(
            super::flat_field_code(ParserField::Operator) == FieldCode::from(Field::Operator)
                && super::node_from_kind(NodeKind::BinaryOperator) == Node::BinaryOperator,
        )),
        Given::SiblingEdgeMapping => Ok(Seen::Flag(
            super::flat_sibling_edges(SiblingPosition::Only) == SiblingEdges::Neither
                && super::flat_sibling_edges(SiblingPosition::First) == SiblingEdges::NoPrev
                && super::flat_sibling_edges(SiblingPosition::Middle) == SiblingEdges::Both
                && super::flat_sibling_edges(SiblingPosition::Last) == SiblingEdges::NoNext,
        )),
        Given::FlatNodeSize => Ok(Seen::Size(size_of::<FlatNode<NodeKind, ParserField>>())),
        Given::InvalidSentinelIndex => {
            let raw = usize::try_from(NO_NODE).unwrap_or(usize::MAX);
            let idx = super::try_node_index(raw)?;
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
