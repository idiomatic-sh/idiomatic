//! Unit tests for pure-Rust `flat_tree::schemas` span conversion and flat-tree validation.

use super::super::schemas::{self, ByteRangeSpanSchema};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use ryo_language::{ByteSpan, FieldCode, Offset};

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
        name: CaseName("byte_range_span_schema_converts_offsets"),
        word: Word::Succeeds,
        input: || Given::RangeSpan,
        expect: Expect::Value(Seen::Span(ByteSpan {
            start: Offset(4_u32),
            end: Offset(9_u32),
        })),
    },
    Case {
        name: CaseName("operator_field_code_is_nonzero"),
        word: Word::Succeeds,
        input: || Given::OperatorFieldMapped,
        expect: Expect::Value(Seen::FieldMapped(true)),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::RangeSpan => Seen::Span(ByteSpan::from(ByteRangeSpanSchema {
            start: 4_usize,
            end: 9_usize,
        })),
        Given::OperatorFieldMapped => {
            Seen::FieldMapped(FieldCode::from(Field::Operator).0 != 0_u16)
        }
    }
}

#[test]
fn succeeds() {
    let storage = schemas::new_storage::<()>();
    assert_eq!(storage.nodes.capacity(), 0_usize);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
