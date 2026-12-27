//! Unit tests for `ts_yaml::schemas` grammar tables and span conversion schemas.

use super::super::schemas::{self, OffsetOverflow, TsRangeSpanSchema};
use crate::cases::{self, Case, CaseName, Expect, Word};
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, Offset};

#[derive(Clone, Copy, Debug)]
enum Given {
    SpanWithBom,
    TablesBuilt,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Span(ByteSpan),
    HasKeyAndValueFields(bool),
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
        name: CaseName("tables_bind_key_and_value_field_ids"),
        word: Word::Succeeds,
        input: || Given::TablesBuilt,
        expect: Expect::Value(Seen::HasKeyAndValueFields(true)),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::SpanWithBom => Seen::Span(ByteSpan::from(TsRangeSpanSchema {
            start: 2_usize,
            end: 7_usize,
            bom: Offset::from(3_u32),
        })),
        Given::TablesBuilt => {
            let tables = schemas::build_tables(&schemas::yaml_language());
            Seen::HasKeyAndValueFields(
                tables.key_field_id != 0_u16 && tables.value_field_id != 0_u16,
            )
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn rejects_unrepresentable_source_len_and_bom_overflow() {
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
        assert_eq!(
            schemas::checked_offset(over_max, Offset::from(0_u32)),
            Err(OffsetOverflow)
        );
    }
    assert_eq!(
        schemas::checked_offset(max_u32 - 3_usize, Offset::from(3_u32)),
        Ok(Offset::from(u32::MAX))
    );
    assert_eq!(
        schemas::checked_offset(max_u32 - 2_usize, Offset::from(3_u32)),
        Err(OffsetOverflow)
    );
    assert_eq!(
        schemas::checked_offset(max_u32, Offset::from(1_u32)),
        Err(OffsetOverflow)
    );
}
