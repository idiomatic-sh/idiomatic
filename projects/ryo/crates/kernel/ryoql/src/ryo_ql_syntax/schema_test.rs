//! Owned and borrowed sources share a validation boundary.
use super::errors::QueryBundleError;
use super::schema::RyoQlQuery;
use super::types::{QueryText, QueryView};

#[test]
fn checked_queries_agree_across_ownership() {
    for spelling in ["", "  \n", "  source  "] {
        let borrowed = RyoQlQuery::try_from(QueryView::from(spelling));
        let owned = RyoQlQuery::try_from(QueryText::from(String::from(spelling)));
        if spelling.trim().is_empty() {
            assert!(matches!(borrowed, Err(QueryBundleError::BlankQuery)));
            assert!(matches!(owned, Err(QueryBundleError::BlankQuery)));
        } else {
            assert_eq!(
                borrowed.expect("valid source"),
                owned.expect("valid source")
            );
        }
    }
}

#[test]
fn checked_module_ids_reject_unicode_whitespace_and_preserve_authored_bytes() {
    use super::schema::CheckedSourceId;
    for invalid in ["", " \t\n", "\u{2003}"] {
        assert!(matches!(
            CheckedSourceId::try_from(QueryView::from(invalid)),
            Err(QueryBundleError::BlankSourceId)
        ));
    }
    let input = "  règles  ";
    let checked = CheckedSourceId::try_from(QueryView::from(input)).expect("nonblank id");
    assert_eq!(
        super::types::QuerySourceId::from(checked).to_string(),
        input
    );
}
