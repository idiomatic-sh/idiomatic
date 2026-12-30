//! Unit tests for `pulldown_tree::schemas` span conversion and lexical helper schemas.

use super::super::schemas::{self, SourceSpanSchema};
use super::super::types::{MdSource, NumericVal, OffsetOverflow, SourcePos};
use crate::cases::{self, Case, CaseName, Expect, Word};
use pulldown_cmark::HeadingLevel;
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, Offset};

#[derive(Clone, Copy, Debug)]
enum Given {
    SpanWithBom,
    HeadingH3,
    NormalizedLabel(&'static str),
    AtxHeading(&'static str),
    UnrepresentableSourceLenAndOverflow,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Span(ByteSpan),
    Level(NumericVal),
    Label(&'static str),
    AtxContentLen(usize),
    OverflowChecked,
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_span_schema_applies_bom_shift"),
        word: Word::Succeeds,
        input: || Given::SpanWithBom,
        expect: Expect::Value(Seen::Span(ByteSpan {
            start: Offset(5_u32),
            end: Offset(10_u32),
        })),
    },
    Case {
        name: CaseName("heading_level_h3_maps_to_three"),
        word: Word::Succeeds,
        input: || Given::HeadingH3,
        expect: Expect::Value(Seen::Level(NumericVal(3_i64))),
    },
    Case {
        name: CaseName("label_normalization_lowercases_and_collapses_spaces"),
        word: Word::Succeeds,
        input: || Given::NormalizedLabel("  Foo   Bar  "),
        expect: Expect::Value(Seen::Label("foo bar")),
    },
    Case {
        name: CaseName("atx_heading_splits_trimmed_content"),
        word: Word::Succeeds,
        input: || Given::AtxHeading("## Hello ##\n"),
        expect: Expect::Value(Seen::AtxContentLen(5_usize)),
    },
    Case {
        name: CaseName("rejects_unrepresentable_source_len_and_bom_overflow"),
        word: Word::Succeeds,
        input: || Given::UnrepresentableSourceLenAndOverflow,
        expect: Expect::Value(Seen::OverflowChecked),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::SpanWithBom => Seen::Span(ByteSpan::from(SourceSpanSchema {
            bom: Offset::from(3_u32),
            start: SourcePos(2_usize),
            end: SourcePos(7_usize),
        })),
        Given::HeadingH3 => Seen::Level(schemas::heading_level_num(HeadingLevel::H3)),
        Given::NormalizedLabel(raw) => {
            let normalized = schemas::normalize_label(raw);
            assert_eq!(normalized.0, "foo bar");
            Seen::Label("foo bar")
        }
        Given::AtxHeading(raw) => {
            let parts = schemas::split_atx_heading(MdSource(raw), 0_usize, raw.len());
            Seen::AtxContentLen(parts.content_end.0.saturating_sub(parts.content_start.0))
        }
        Given::UnrepresentableSourceLenAndOverflow => {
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
                    schemas::checked_offset(Offset::from(0_u32), SourcePos(over_max)),
                    Err(OffsetOverflow(SourcePos(over_max)))
                );
            }
            assert_eq!(
                schemas::checked_offset(Offset::from(3_u32), SourcePos(max_u32 - 3_usize)),
                Ok(Offset::from(u32::MAX))
            );
            assert_eq!(
                schemas::checked_offset(Offset::from(3_u32), SourcePos(max_u32 - 2_usize)),
                Err(OffsetOverflow(SourcePos(max_u32 - 2_usize)))
            );
            assert_eq!(
                schemas::checked_offset(Offset::from(1_u32), SourcePos(max_u32)),
                Err(OffsetOverflow(SourcePos(max_u32)))
            );
            Seen::OverflowChecked
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
