//! Source attribution retains the actual validation fault and optional source.
use super::errors::ValidationError;
use super::errors::attributed;
use crate::cases_test as cases;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QueryView;

#[test]
fn origin_attaches_to_the_original_error_only_when_supplied() {
    let fault = || ValidationError::BlankObservation {
        span: crate::cases::span(2, 4),
    };
    let origin = QueryOrigin {
        source_id: QueryView::from("imported").into(),
        span: crate::cases::span(5, 9),
        trace: Vec::new().into(),
    };
    assert_eq!(attributed(fault(), None), fault());
    assert_eq!(
        attributed(fault(), Some(&origin)),
        ValidationError::Located {
            origin,
            error: Box::new(fault())
        }
    );
}
