//! Unit tests for typing argument lookup, column checks, and scope helpers.

use super::interface::ChecksServicePort;
use crate::typing::concepts::checks::service::{
    ensure_new_column, find_column, has_file_or_node, open_col,
};
use crate::typing::types::{ArgWord, ColumnKey, ColumnPresence};
use ryo_ryoql::QuerySpan;
use ryo_table::table::types::CellKind;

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
    use ryo_table::table::types::ColumnName;
    let log = crate::cases::TestEventLog::default();
    let owner = super::factory::new(&log);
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
        Err(crate::typing::errors::TypingError::UnknownColumn { .. })
    ));
    assert!(matches!(
        owner.output_headings(&fields, &file, &[id, absent], span),
        Err(crate::typing::errors::TypingError::UnknownColumn { .. })
    ));
    assert_eq!(crate::cases::count_enters(&log.events(), point), 3);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 3);
}

#[test]
fn checks_contract() {
    check(&super::factory::new(&instrumentation::Off));
}

fn check(service: &impl ChecksServicePort) {
    use ryo_table::table::types::ColumnName;
    let fields = [
        open_col(ArgWord("file".to_owned()), CellKind::File),
        open_col(ArgWord("id".to_owned()), CellKind::Node),
    ];
    let file = ColumnName::from("file".to_owned());
    let id = ColumnName::from("id".to_owned());
    let span = QuerySpan {
        start: 3_usize.into(),
        end: 7_usize.into(),
    };
    assert_eq!(
        service.output_headings(&fields, &file, std::slice::from_ref(&id), span),
        Ok(vec![file.clone(), id.clone()])
    );
    assert_eq!(
        service.output_headings(&fields[..1], &file, &[id], span),
        Err(crate::typing::errors::TypingError::UnknownColumn {
            name: crate::lower::types::WrittenText::from("id".to_owned()),
            span
        })
    );
}
