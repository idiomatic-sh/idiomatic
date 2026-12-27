//! Unit tests for `swc_html_tree::schemas` span conversion and namespace schemas.

use super::super::schemas::{self, SwcSpanSchema};
use crate::cases::{self, Case, CaseName, Expect, Word};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Offset};
use swc_common::{BytePos, DUMMY_SP, Span};
use swc_html_ast::Namespace;

#[derive(Clone, Copy, Debug)]
enum Given {
    RealSpanWithBom,
    DummySpan,
    NamespaceSvg,
    SiblingEdges(usize, usize),
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Span(ByteSpan),
    Namespace(&'static str),
    Edges(SiblingEdges),
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("swc_span_schema_converts_one_based_span_with_bom"),
        word: Word::Succeeds,
        input: || Given::RealSpanWithBom,
        expect: Expect::Value(Seen::Span(ByteSpan {
            start: Offset(4_u32),
            end: Offset(9_u32),
        })),
    },
    Case {
        name: CaseName("dummy_span_maps_to_zero_span"),
        word: Word::Succeeds,
        input: || Given::DummySpan,
        expect: Expect::Value(Seen::Span(ByteSpan {
            start: Offset(0_u32),
            end: Offset(0_u32),
        })),
    },
    Case {
        name: CaseName("svg_namespace_formats_short_name"),
        word: Word::Succeeds,
        input: || Given::NamespaceSvg,
        expect: Expect::Value(Seen::Namespace("svg")),
    },
    Case {
        name: CaseName("first_of_two_has_no_prev_edge"),
        word: Word::Succeeds,
        input: || Given::SiblingEdges(0_usize, 2_usize),
        expect: Expect::Value(Seen::Edges(SiblingEdges::NoPrev)),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::RealSpanWithBom => Seen::Span(ByteSpan::from(SwcSpanSchema {
            span: Span::new(BytePos(2_u32), BytePos(7_u32)),
            bom: Offset::from(3_u32),
        })),
        Given::DummySpan => Seen::Span(ByteSpan::from(SwcSpanSchema {
            span: DUMMY_SP,
            bom: Offset::from(3_u32),
        })),
        Given::NamespaceSvg => Seen::Namespace(schemas::namespace_short(Namespace::SVG)),
        Given::SiblingEdges(index, len) => Seen::Edges(schemas::sibling_edges_at(index, len)),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn rejects_oversized_html_source_len() {
    use ryo_language::connection::errors::WalkError;

    let max_u32 = usize::try_from(u32::MAX).expect("64-bit usize holds u32::MAX");
    assert_eq!(
        schemas::validate_source_len(max_u32 - 1_usize),
        Ok(Offset::from(u32::MAX - 1_u32))
    );
    assert_eq!(
        schemas::validate_source_len(max_u32),
        Err(WalkError::Library),
        "u32::MAX overflows 1-based SWC BytePos"
    );
    assert_eq!(
        schemas::validate_source_len(usize::MAX),
        Err(WalkError::Library)
    );
}
