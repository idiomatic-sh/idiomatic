//! Fixed row kind and report spelling boundaries.
use super::types::Missing;
#[test]
fn report_inputs_keep_the_literal_row_kind_and_missing_location() {
    use super::{constants::UNLOCATED, service::row_kind_literal};
    const TOKEN: crate::RowKind = row_kind_literal(b"token");
    assert_eq!(Missing::Kind(TOKEN), Missing::Kind("token".into()));
    assert_eq!(<&str>::from(UNLOCATED), "unlocated");
}
