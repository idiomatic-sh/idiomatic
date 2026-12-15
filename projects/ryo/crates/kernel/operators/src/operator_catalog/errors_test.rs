//! Operator refusals preserve the ordered diagnostic from the table that supplied the schema.
use super::errors::{NoColumnNamedFault, OperatorFault};
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn missing_column_identifies_the_borrowed_schema_in_declared_order() {
    let columns = ["origin", "destination"].map(|spelling| ShapeColumn {
        name: spelling.to_owned().into(),
        kind: CellKind::Node,
    });
    let fault = OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
        name: "ordinal".to_owned().into(),
        shape: columns.to_vec().into(),
    }));
    assert_eq!(
        fault.to_string(),
        r#"no column ordinal in ["origin", "destination"]"#
    );
}

#[test]
fn operator_fault_stays_compact_for_register_return() {
    assert!(size_of::<OperatorFault>() <= 16);
    assert!(size_of::<Result<ryo_table::table::types::Position, OperatorFault>>() <= 16);
    assert!(size_of::<Result<ryo_table::table::types::CellWord, OperatorFault>>() <= 16);
}
