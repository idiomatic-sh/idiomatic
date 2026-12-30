//! Unit tests for `html5gum_tree::schemas` span conversion and namespace schemas.

use super::super::schemas;
use super::super::types::HtmlNamespace;
use crate::cases::{self, Case, CaseName, Expect, Word};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Offset};

#[derive(Clone, Copy, Debug)]
enum Given {
    SpanWithBom,
    NamespaceSvg,
    SiblingEdges(usize, usize),
    OversizedSourceLen,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Span(ByteSpan),
    Namespace(&'static str),
    Edges(SiblingEdges),
    OversizedRejected,
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("offset_span_shifts_by_bom"),
        word: Word::Succeeds,
        input: || Given::SpanWithBom,
        expect: Expect::Value(Seen::Span(ByteSpan {
            start: Offset(4_u32),
            end: Offset(9_u32),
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
    Case {
        name: CaseName("rejects_oversized_html_source_len"),
        word: Word::Succeeds,
        input: || Given::OversizedSourceLen,
        expect: Expect::Value(Seen::OversizedRejected),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::SpanWithBom => {
            Seen::Span(schemas::offset_span(1_usize, 6_usize, Offset::from(3_u32)))
        }
        Given::NamespaceSvg => Seen::Namespace(schemas::namespace_short(HtmlNamespace::Svg)),
        Given::SiblingEdges(index, len) => Seen::Edges(schemas::sibling_edges_at(index, len)),
        Given::OversizedSourceLen => {
            let max_ok =
                usize::try_from((1_u32 << 31_u32) - 1_u32).expect("64-bit usize holds 2^31 - 1");
            assert_eq!(
                schemas::validate_source_len(max_ok),
                Ok(Offset::from((1_u32 << 31_u32) - 1_u32))
            );
            assert_eq!(
                schemas::validate_source_len(max_ok + 1_usize),
                Err(WalkError::Library),
                "2^31 overflows 31-bit TextRef length tag"
            );
            assert_eq!(
                schemas::validate_source_len(usize::MAX),
                Err(WalkError::Library)
            );
            Seen::OversizedRejected
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
