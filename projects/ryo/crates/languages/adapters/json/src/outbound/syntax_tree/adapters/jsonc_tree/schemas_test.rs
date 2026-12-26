//! Unit tests for `jsonc_tree::schemas` span conversion and parser option schemas.

use super::super::schemas::{self, RangeSpanSchema};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::JsonDialect;
use jsonc_parser::common::Range;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Offset, TokenDemand};

#[derive(Clone, Copy, Debug)]
enum Given {
    SpanWithBom,
    DialectOptions(JsonDialect),
    CollectTokens(TokenDemand),
    SiblingEdges(usize, usize),
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Span(ByteSpan),
    AllowsComments(bool),
    CollectsTokens(bool),
    Edges(SiblingEdges),
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("range_span_schema_applies_bom_shift"),
        word: Word::Succeeds,
        input: || Given::SpanWithBom,
        expect: Expect::Value(Seen::Span(ByteSpan {
            start: Offset(5_u32),
            end: Offset(10_u32),
        })),
    },
    Case {
        name: CaseName("strict_json_disallows_comments"),
        word: Word::Succeeds,
        input: || Given::DialectOptions(JsonDialect::Strict),
        expect: Expect::Value(Seen::AllowsComments(false)),
    },
    Case {
        name: CaseName("jsonc_allows_comments"),
        word: Word::Succeeds,
        input: || Given::DialectOptions(JsonDialect::Jsonc),
        expect: Expect::Value(Seen::AllowsComments(true)),
    },
    Case {
        name: CaseName("with_tokens_enables_token_collection"),
        word: Word::Succeeds,
        input: || Given::CollectTokens(TokenDemand::WithTokens),
        expect: Expect::Value(Seen::CollectsTokens(true)),
    },
    Case {
        name: CaseName("middle_sibling_has_both_edges"),
        word: Word::Succeeds,
        input: || Given::SiblingEdges(1_usize, 3_usize),
        expect: Expect::Value(Seen::Edges(SiblingEdges::Both)),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::SpanWithBom => Seen::Span(ByteSpan::from(RangeSpanSchema {
            range: Range {
                start: 2_usize,
                end: 7_usize,
            },
            bom: Offset::from(3_u32),
        })),
        Given::DialectOptions(dialect) => {
            Seen::AllowsComments(schemas::parse_options(dialect).allow_comments)
        }
        Given::CollectTokens(demand) => Seen::CollectsTokens(schemas::collect_options(demand).tokens),
        Given::SiblingEdges(index, len) => Seen::Edges(schemas::sibling_edges_at(index, len)),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
