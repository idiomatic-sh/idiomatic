//! Unit tests for typing argument lookup, column checks, and scope helpers.

use crate::typing::concepts::checks::service::{
    ensure_new_column, find_column, has_file_or_node, open_col,
};
use crate::typing::types::{ArgWord, ColumnKey, ColumnPresence};
use ryo_ryoql::QuerySpan;
use ryo_table::CellKind;

#[test]
fn typing_arguments_checks_columns_and_duplicates() {
    let span = QuerySpan {
        start: 0_usize.into(),
        end: 1_usize.into(),
    };
    let fields = vec![
        open_col(ArgWord(String::from("id")), CellKind::Node),
        open_col(ArgWord(String::from("file")), CellKind::File),
    ];
    assert_eq!(
        find_column(&fields, ColumnKey("file"), span)
            .expect("file column")
            .kind,
        CellKind::File
    );
    let _missing = find_column(&fields, ColumnKey("missing"), span).expect_err("missing column");
    let _dup = ensure_new_column(&fields, ColumnKey("id"), span).expect_err("duplicate column");
    ensure_new_column(&fields, ColumnKey("fresh"), span).expect("fresh column");
    assert_eq!(has_file_or_node(&fields), ColumnPresence::Present);
}

#[test]
fn output_checks_preserve_field_order_and_require_subject_and_every_key() {
    use crate::typing::concepts::checks::service::OutputChecks;
    use ryo_table::ColumnName;
    let log = crate::cases::TestEventLog::default();
    let owner = OutputChecks::new(log.clone());
    let point = "ryo_plan::typing::concepts::checks::service::output_headings";
    let fields = [
        open_col(ArgWord(String::from("id")), CellKind::Node),
        open_col(ArgWord(String::from("file")), CellKind::File),
    ];
    let span = QuerySpan {
        start: 0_usize.into(),
        end: 1_usize.into(),
    };
    let id = ColumnName::from(String::from("id"));
    let file = ColumnName::from(String::from("file"));
    let absent = ColumnName::from(String::from("absent"));
    assert_eq!(
        owner
            .output_headings(&fields, &file, std::slice::from_ref(&id), span)
            .expect("valid emit"),
        [id.clone(), file.clone()]
    );
    assert!(matches!(
        owner.output_headings(&fields, &absent, &[], span),
        Err(crate::TypingError::UnknownColumn { .. })
    ));
    assert!(matches!(
        owner.output_headings(&fields, &file, &[id, absent], span),
        Err(crate::TypingError::UnknownColumn { .. })
    ));
    assert_eq!(crate::cases::count_enters(&log.events(), point), 3);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 3);
}
