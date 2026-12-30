//! Shared mixed token/node fixture provider for structural equivalence tests.

#![cfg(test)]

use super::super::harness::fixtures::{self as harness, FixtureProvider};
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{FieldCode, KindBits, SyntaxAcceptance};
use std::cell::Cell;

pub(super) fn mixed_token_node_provider() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 10, vec![1, 2]),
            harness::make_node(2, 1, 0, 3, Vec::new()),
            harness::make_node(3, 2, 6, 9, Vec::new()),
        ],
        tokens: vec![
            (
                0,
                SyntaxToken {
                    kind: KindBits(52),
                    field: FieldCode::NO_FIELD,
                    span: harness::span(3, 4),
                    significance: TokenSignificance::Trivia,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(50),
                    field: FieldCode(1),
                    span: harness::span(4, 5),
                    significance: TokenSignificance::Significant,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(51),
                    field: FieldCode(2),
                    span: harness::span(9, 10),
                    significance: TokenSignificance::Significant,
                },
            ),
        ],
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}
