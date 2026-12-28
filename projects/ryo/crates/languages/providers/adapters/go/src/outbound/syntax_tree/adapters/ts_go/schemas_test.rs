//! Exhaustive `ryo_parser_go` -> `ryo_go` vocabulary mapping and 16-byte layout contract tests.

use super::super::schemas;
use super::super::types::GoFlatNode;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_parser_go::{GoField, GoNodeKind, GoTokenKind};
use strum::EnumCount as _;

type Input = ();
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("all_parser_go_nodes_tokens_and_fields_match_provider_vocabulary"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(Node::COUNT + Token::COUNT + Role::COUNT),
}];

fn subject((): Input) -> Value {
    assert_eq!(size_of::<GoFlatNode>(), 16_usize);
    assert_eq!(GoNodeKind::COUNT, Node::COUNT);
    assert_eq!(GoField::COUNT, Role::COUNT);
    assert_eq!(GoTokenKind::COUNT, Token::COUNT);

    let mut seen_tokens = std::collections::HashSet::with_capacity(GoTokenKind::COUNT);
    for (idx, tok) in GoTokenKind::ALL.into_iter().enumerate() {
        assert_eq!(usize::try_from(tok.bit_index()), Ok(idx));
        let mapped = schemas::go_token_to_token(tok);
        assert!(seen_tokens.insert(mapped));
    }
    assert_eq!(seen_tokens.len(), Token::COUNT);

    GoNodeKind::COUNT + GoTokenKind::COUNT + GoField::COUNT
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn rejects_node_index_overflow() {
    assert_eq!(schemas::try_node_index(usize::MAX), Err(WalkError::Library));
    let sentinel = usize::try_from(u32::MAX).expect("64-bit usize holds u32::MAX");
    assert_eq!(schemas::try_node_index(sentinel), Err(WalkError::Library));
}
