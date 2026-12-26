//! Unit tests for `pulldown_tree::schemas` span conversion and lexical helper schemas.

use super::super::schemas::{self, SourceSpanSchema};
use super::super::types::{MdSource, SourcePos};
use crate::cases::{self, Case, CaseName, Expect, Word};
use pulldown_cmark::HeadingLevel;
use ryo_language::{ByteSpan, Offset};

#[derive(Clone, Copy, Debug)]
enum Given {
    SpanWithBom,
    HeadingH3,
    NormalizedLabel(&'static str),
    AtxHeading(&'static str),
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Span(ByteSpan),
    Level(i64),
    Label(&'static str),
    AtxContentLen(usize),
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
        expect: Expect::Value(Seen::Level(3_i64)),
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
            assert_eq!(normalized, "foo bar");
            Seen::Label("foo bar")
        }
        Given::AtxHeading(raw) => {
            let parts = schemas::split_atx_heading(MdSource(raw), 0_usize, raw.len());
            Seen::AtxContentLen(parts.content_end.0.saturating_sub(parts.content_start.0))
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
