//! Exhaustive `ryo_parser_go` -> `ryo_go` vocabulary mapping and 16-byte layout contract tests.

use super::super::schemas;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_parser::tree::types::FlatNode;
use ryo_parser_go::{Field, NodeKind, Token as ParserToken};
use std::collections::HashSet;
use strum::EnumCount as _;

/// Scenarios verified for Go schema projections and index conversions.
#[derive(Clone, Copy)]
enum Scenario {
    /// All parser-go nodes, tokens, and fields match the provider vocabulary and 16-byte flat layout.
    VocabularyLayout,
    /// `usize::MAX` overflows the 32-bit node index range.
    OverflowMax,
    /// Sentinel `u32::MAX` is rejected as an invalid node index.
    OverflowSentinel,
}

type Input = Scenario;
type Value = usize;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("all_parser_go_nodes_tokens_and_fields_match_provider_vocabulary"),
        word: Word::Succeeds,
        input: || Scenario::VocabularyLayout,
        expect: Expect::Value(Node::COUNT + Token::COUNT + Role::COUNT),
    },
    Case {
        name: CaseName("rejects_usize_max_node_index_overflow"),
        word: Word::Refuses,
        input: || Scenario::OverflowMax,
        expect: Expect::Error(WalkError::Library),
    },
    Case {
        name: CaseName("rejects_sentinel_u32_max_node_index"),
        word: Word::Refuses,
        input: || Scenario::OverflowSentinel,
        expect: Expect::Error(WalkError::Library),
    },
];

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::VocabularyLayout => {
            assert_eq!(size_of::<FlatNode<NodeKind, Field>>(), 16_usize);
            assert_eq!(NodeKind::COUNT, Node::COUNT);
            assert_eq!(Field::COUNT, Role::COUNT);
            assert_eq!(ParserToken::COUNT, Token::COUNT);

            let mut seen_tokens = HashSet::with_capacity(ParserToken::COUNT);
            for (idx, tok) in ParserToken::ALL.into_iter().enumerate() {
                assert_eq!(usize::try_from(tok.bit_index().0), Ok(idx));
                let mapped = schemas::go_token_to_token(tok);
                assert!(seen_tokens.insert(mapped));
            }
            assert_eq!(seen_tokens.len(), ParserToken::COUNT);

            Ok(NodeKind::COUNT + ParserToken::COUNT + Field::COUNT)
        }
        Scenario::OverflowMax => Ok(schemas::u32_to_usize(schemas::try_node_index(usize::MAX)?)),
        Scenario::OverflowSentinel => {
            let sentinel = usize::try_from(u32::MAX).expect("64-bit usize holds u32::MAX");
            Ok(schemas::u32_to_usize(schemas::try_node_index(sentinel)?))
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
