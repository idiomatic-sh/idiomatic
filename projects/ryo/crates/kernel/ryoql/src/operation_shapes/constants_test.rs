//! The fragment parameter vocabulary and relation column vocabulary have distinct boundaries.
use super::constants::fragment_scalar_kind_named;
use super::constants::relation_cell_kind_named;
use crate::ryo_ql_syntax::types::ParameterType;
use ryo_table::table::types::CellKind;

#[test]
fn fragment_parameter_and_relation_column_types_use_their_own_vocabulary() {
    for spelling in ["integer", "number"] {
        assert_eq!(
            fragment_scalar_kind_named(spelling),
            Some(ParameterType::Number)
        );
        assert_eq!(relation_cell_kind_named(spelling), Some(CellKind::Number));
    }
    assert_eq!(relation_cell_kind_named("node"), Some(CellKind::Node));
    assert_eq!(fragment_scalar_kind_named("node"), None);
    assert_eq!(
        fragment_scalar_kind_named("string"),
        Some(ParameterType::Text)
    );
    assert_eq!(relation_cell_kind_named("string"), None);
}
