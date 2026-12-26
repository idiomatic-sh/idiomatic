//! Unit tests for `ts_tree::schemas` span conversion and Haskell grammar tables.

use super::super::schemas::{self, TsRangeSpanSchema};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use ryo_language::{ByteSpan, Offset};
use tree_sitter::Language;

#[derive(Clone, Copy, Debug)]
enum Given {
    RangeSpan,
    OperatorFieldMapped,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Span(ByteSpan),
    FieldMapped(bool),
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("ts_range_span_schema_converts_offsets"),
        word: Word::Succeeds,
        input: || Given::RangeSpan,
        expect: Expect::Value(Seen::Span(ByteSpan {
            start: Offset(4_u32),
            end: Offset(9_u32),
        })),
    },
    Case {
        name: CaseName("grammar_tables_map_operator_field"),
        word: Word::Succeeds,
        input: || Given::OperatorFieldMapped,
        expect: Expect::Value(Seen::FieldMapped(true)),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::RangeSpan => Seen::Span(ByteSpan::from(TsRangeSpanSchema {
            start: 4_usize,
            end: 9_usize,
        })),
        Given::OperatorFieldMapped => {
            let lang = Language::new(tree_sitter_haskell::LANGUAGE);
            let tables = schemas::build_tables(&lang);
            Seen::FieldMapped(schemas::ts_field_id_for(&tables, Field::Operator) != 0_u16)
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
