//! Representation boundaries used by the row-writer contract.
use super::types::{ReportText, RowKind};
#[test]
fn writers_borrow_reports_and_static_row_kinds() {
    let report = String::from("missing token");
    assert_eq!(
        <&str>::from(ReportText::from(report.as_str())).as_ptr(),
        report.as_ptr()
    );
    assert_eq!(<&str>::from(RowKind::from("token")), "token");
}
