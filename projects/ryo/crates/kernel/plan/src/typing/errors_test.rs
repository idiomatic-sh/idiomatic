//! Unit tests covering every [`TypingError`] variant's display wording and [`CheckError`] conversion.

use crate::lower::errors::WrittenText;
use crate::typing::constants::{ARITY_ONE, FAULT_MISSING};
use crate::typing::errors::TypingError;
use crate::typing::types::LocatedFault;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_ryoql::query_tokens::types::QueryOrigin;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_table::table::types::Count;

fn sample_span() -> QuerySpan {
    QuerySpan {
        start: 3_usize.into(),
        end: 9_usize.into(),
    }
}

fn sample_origin() -> QueryOrigin {
    QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from("typing/errors_test")),
        span: sample_span(),
        trace: vec![].into(),
    }
}

fn check_unlocated(error: TypingError, expected: &str) -> CheckError {
    assert_eq!(error.to_string(), expected);
    CheckError::from(LocatedFault {
        origin: Attribution::Unlocated,
        error,
    })
}

#[test]
fn semantic_span_and_source_matches_variants_format_and_convert() {
    let span = sample_span();
    let cases = [
        (
            TypingError::SemanticArgument {
                name: WrittenText::from("bogus".to_owned()),
                span,
            },
            "semantic call has an extra or repeated argument `bogus`",
        ),
        (
            TypingError::CrossFileSemantic { span },
            "semantic call requires per-file input",
        ),
        (
            TypingError::InvalidSemanticLiteral { span },
            "semantic call has an invalid context or width",
        ),
        (
            TypingError::SpanBoundsArgument {
                name: WrittenText::from("extra".to_owned()),
                span,
            },
            "span-bounds has an extra or repeated argument `extra`",
        ),
        (
            TypingError::SourceMatchesArgument {
                name: WrittenText::from("dup".to_owned()),
                span,
            },
            "source-matches has an extra or repeated argument `dup`",
        ),
        (
            TypingError::CrossFileSourceMatches { span },
            "source-matches requires per-file input",
        ),
        (
            TypingError::SourceMatchesLinePair { span },
            "source-matches requires both `base-line` and `line-output`, or neither",
        ),
        (
            TypingError::SourceMatchesCapturePair { span },
            "source-matches requires `capture` with `capture-output`, and capture-line-output requires `base-line`",
        ),
        (
            TypingError::SourceMatchesCaptureMissing {
                name: WrittenText::from("cap".to_owned()),
                span,
            },
            "source-matches regex has no named capture `cap`",
        ),
        (
            TypingError::SpanArgument {
                name: WrittenText::from("odd".to_owned()),
                span,
            },
            "span-between has an extra or repeated argument `odd`",
        ),
        (
            TypingError::CrossFileSpan { span },
            "span-between requires per-file input",
        ),
        (
            TypingError::CrossFileSpanKey { span },
            "a step keyed on spans alone needs per-file input; key it by `file` or a node as well",
        ),
    ];

    for (error, expected) in cases {
        let check = check_unlocated(error.clone(), expected);
        assert!(matches!(
            error,
            TypingError::SemanticArgument { .. }
                | TypingError::CrossFileSemantic { .. }
                | TypingError::InvalidSemanticLiteral { .. }
                | TypingError::SpanBoundsArgument { .. }
                | TypingError::SourceMatchesArgument { .. }
                | TypingError::CrossFileSourceMatches { .. }
                | TypingError::SourceMatchesLinePair { .. }
                | TypingError::SourceMatchesCapturePair { .. }
                | TypingError::SourceMatchesCaptureMissing { .. }
                | TypingError::SpanArgument { .. }
                | TypingError::CrossFileSpan { .. }
                | TypingError::CrossFileSpanKey { .. }
        ));
        assert!(matches!(check, CheckError::Invalid { .. }));
    }
}

#[test]
fn graph_fragment_and_scope_variants_format_and_convert() {
    let span = sample_span();
    let origin = sample_origin();
    let cases = [
        (
            TypingError::MixedVertices { span },
            "a closure, follow or cycles step needs a source and a destination of one kind",
        ),
        (
            TypingError::FragmentContract {
                message: WrittenText::from("mismatch".to_owned()),
                origin: Box::new(origin),
            },
            "fragment relation contract is not satisfied: mismatch",
        ),
        (
            TypingError::DuplicateOutput {
                name: WrittenText::from("out".to_owned()),
                span,
            },
            "output column `out` already exists",
        ),
        (
            TypingError::InvalidRegex {
                reason: WrittenText::from(String::from("unclosed")),
                span,
            },
            "invalid regular expression: unclosed",
        ),
        (
            TypingError::UnknownRelation {
                name: WrittenText::from("missing-rel".to_owned()),
                span,
            },
            "no relation named `missing-rel`",
        ),
        (
            TypingError::UnknownStep {
                name: WrittenText::from("prev".to_owned()),
                span,
            },
            "no step named `prev` above this line",
        ),
        (
            TypingError::UnknownColumn {
                name: WrittenText::from("col".to_owned()),
                span,
            },
            "no column named `col` here",
        ),
        (
            TypingError::NegatedCondition { span },
            "a where here tests conditions as written, not a negated one",
        ),
        (
            TypingError::UnknownSide {
                alias: WrittenText::from("z".to_owned()),
                sides: WrittenText::from("l and r".to_owned()),
                span,
            },
            "no side of the join is named `z`; the join reads l and r",
        ),
        (
            TypingError::UnknownSideColumn {
                alias: WrittenText::from("r".to_owned()),
                name: WrittenText::from("nope".to_owned()),
                span,
            },
            "the side `r` of the join has no column named `nope`",
        ),
    ];

    for (error, expected) in cases {
        let check = check_unlocated(error.clone(), expected);
        if matches!(error, TypingError::FragmentContract { .. }) {
            assert!(matches!(check, CheckError::Located { .. }));
        } else if matches!(error, TypingError::UnknownRelation { .. }) {
            assert!(matches!(check, CheckError::UnknownRelation { .. }));
        } else {
            assert!(matches!(
                error,
                TypingError::MixedVertices { .. }
                    | TypingError::DuplicateOutput { .. }
                    | TypingError::InvalidRegex { .. }
                    | TypingError::UnknownStep { .. }
                    | TypingError::UnknownColumn { .. }
                    | TypingError::NegatedCondition { .. }
                    | TypingError::UnknownSide { .. }
                    | TypingError::UnknownSideColumn { .. }
            ));
            assert!(matches!(check, CheckError::Invalid { .. }));
        }
    }
}

#[test]
fn kind_and_text_variants_format_and_convert() {
    let span = sample_span();
    let cases = [
        (
            TypingError::KindMismatch { span },
            "cannot compare these two sides",
        ),
        (
            TypingError::OrderNotNumber {
                operator: WrittenText::from("group-min".to_owned()),
                column: WrittenText::from("kind".to_owned()),
                span,
            },
            "`group-min` orders by a number, and its order column `kind` is not one",
        ),
        (
            TypingError::NotText {
                function: WrittenText::from("matches".to_owned()),
                argument: Count::from(1_usize),
                span,
            },
            "`matches` takes text, and its argument 1 is not text",
        ),
        (
            TypingError::NaturalLtNotText {
                argument: Count::from(2_usize),
                span,
            },
            "`natural_lt` takes text, and its argument 2 is not text",
        ),
        (
            TypingError::StartsWithNotText {
                argument: Count::from(1_usize),
                span,
            },
            "`starts_with` takes text, and its argument 1 is not text",
        ),
        (
            TypingError::EndsWithNotText {
                argument: Count::from(2_usize),
                span,
            },
            "`ends_with` takes text, and its argument 2 is not text",
        ),
        (
            TypingError::UnknownWord {
                message: WrittenText::from(
                    "`bad` is not a kind of defines; the kinds are function".to_owned(),
                ),
                span,
            },
            "`bad` is not a kind of defines; the kinds are function",
        ),
    ];
    for (error, expected) in cases {
        let check = check_unlocated(error.clone(), expected);
        assert!(matches!(
            error,
            TypingError::KindMismatch { .. }
                | TypingError::OrderNotNumber { .. }
                | TypingError::NotText { .. }
                | TypingError::NaturalLtNotText { .. }
                | TypingError::StartsWithNotText { .. }
                | TypingError::EndsWithNotText { .. }
                | TypingError::UnknownWord { .. }
        ));
        assert!(matches!(check, CheckError::Type { .. }));
    }
}

#[test]
fn arity_width_and_argument_variants_format_and_convert() {
    let span = sample_span();
    let cases = [
        (
            TypingError::WrittenRowWidth {
                row: Count::from(1_usize),
                expected: Count::from(2_usize),
                found: Count::from(1_usize),
                span,
            },
            "row 1 of `rows` has 1 cells, and `columns` names 2",
        ),
        (
            TypingError::FunctionArity {
                function: WrittenText::from("lower".to_owned()),
                takes: WrittenText::from(String::from(ARITY_ONE)),
                span,
            },
            "`lower` takes one argument",
        ),
        (
            TypingError::BadArgument {
                operation: WrittenText::from("union".to_owned()),
                argument: WrittenText::from("right".to_owned()),
                reason: WrittenText::from(String::from(FAULT_MISSING)),
                span,
            },
            "`union` cannot use its argument `right`: the argument is missing",
        ),
    ];
    for (error, expected) in cases {
        let check = check_unlocated(error.clone(), expected);
        assert!(matches!(
            error,
            TypingError::WrittenRowWidth { .. }
                | TypingError::FunctionArity { .. }
                | TypingError::BadArgument { .. }
        ));
        assert!(matches!(check, CheckError::Invalid { .. }));
    }
}

#[test]
fn located_fault_wraps_check_error_when_attributed() {
    let span = sample_span();
    let origin = sample_origin();
    let converted = CheckError::from(LocatedFault {
        origin: Attribution::Located(origin.clone()),
        error: TypingError::KindMismatch { span },
    });
    assert!(matches!(
        converted,
        CheckError::Located {
            origin: actual_origin,
            error,
        } if actual_origin == origin && matches!(*error, CheckError::Type { .. })
    ));
}
