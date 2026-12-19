//! Expected fixture offsets.
use crate::query_tokens::types::QuerySpan;
use crate::ryo_ql_syntax::schema::{QueryBundle, QueryModuleCatalog, RyoQlQuery};
/// Wrap fixture bytes in a named query.
pub(crate) fn query(text: &str, catalog: &QueryModuleCatalog) -> RyoQlQuery {
    RyoQlQuery::try_from(QueryBundle {
        id: "<query>".into(),
        text: text.into(),
        catalog,
    })
    .expect("named fixture root")
}

pub(crate) fn span(start: usize, end: usize) -> QuerySpan {
    QuerySpan {
        start: start.into(),
        end: end.into(),
    }
}

/// Compare the full half-open byte span produced by the front end with its independent oracle.
pub(crate) fn check_span(actual: QuerySpan, expected: QuerySpan, case: &str) {
    assert_eq!(actual, expected, "{case}");
}
