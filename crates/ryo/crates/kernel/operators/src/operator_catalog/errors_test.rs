//! Operator refusals preserve the ordered diagnostic from the table that supplied the schema.
use super::errors::OperatorFault;
use ryo_table::{CellKind, ShapeColumn};

#[test]
fn missing_column_identifies_the_borrowed_schema_in_declared_order() {
    let columns = ["origin", "destination"].map(|spelling| ShapeColumn {
        name: spelling.to_owned().into(),
        kind: CellKind::Node,
    });
    let fault = OperatorFault::NoColumnNamed {
        name: "ordinal".to_owned().into(),
        shape: columns.to_vec().into(),
    };
    assert_eq!(
        fault.to_string(),
        r#"no column ordinal in ["origin", "destination"]"#
    );
}
