//! Structured refusals preserve the local span, deep origin and display bytes.
use crate::cases_test as cases;
use crate::check::errors::CheckError;
use crate::check::types::RefusedKind;
use crate::check::types::RefusedQuery;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryView;

#[test]
fn refused_query_bytes_preserve_inner_span_and_attribution() {
    for (error, kind, expected) in [
        (
            CheckError::Type {
                message: String::from("incompatible columns").into(),
                span: crate::cases::span(7, 9),
            },
            RefusedKind::Type,
            "incompatible columns",
        ),
        (
            CheckError::Invalid {
                message: String::from("bad declaration").into(),
                span: crate::cases::span(7, 9),
            },
            RefusedKind::Invalid,
            "bad declaration",
        ),
        (
            CheckError::Syntax {
                message: String::from("expected a step").into(),
                span: crate::cases::span(7, 9),
            },
            RefusedKind::Syntax,
            "expected a step at byte 7",
        ),
        (
            CheckError::UnknownRelation {
                name: String::from("missing").into(),
                span: crate::cases::span(7, 9),
            },
            RefusedKind::UnknownRelation,
            "no relation named `missing`",
        ),
    ] {
        if kind == RefusedKind::Type {
            assert!(
                matches!(&error, CheckError::Type { message, .. } if message.to_string() == "incompatible columns")
            );
        }
        let placed = QueryOrigin {
            source_id: QuerySourceId::from(QueryView::from("module")),
            span: crate::cases::span(0, 15),
            trace: vec![].into(),
        };
        let refused = RefusedQuery::from(CheckError::Located {
            error: Box::new(error),
            origin: placed.clone(),
        });
        assert_eq!(refused.kind, kind);
        assert_eq!(refused.span, crate::cases::span(7, 9));
        assert_eq!(refused.origin, Attribution::Located(placed));
        assert_eq!(refused.to_string(), expected);
    }
}

#[test]
fn observation_refusal_preserves_the_distinct_diagnostic_and_transport_message() {
    let error = CheckError::ObservationInputs {
        message: "shadow".to_owned().into(),
    };
    assert!(
        matches!(&error, CheckError::ObservationInputs { message } if message.to_string() == "shadow")
    );
    assert_eq!(error.to_string(), "invalid observation inputs: shadow");
    let refusal = RefusedQuery::from(error);
    assert_eq!(refusal.kind, RefusedKind::Invalid);
    assert_eq!(refusal.to_string(), "shadow");
    assert_eq!(refusal.span, crate::cases::span(0, 0));
    assert_eq!(refusal.origin, Attribution::Unlocated);
}
