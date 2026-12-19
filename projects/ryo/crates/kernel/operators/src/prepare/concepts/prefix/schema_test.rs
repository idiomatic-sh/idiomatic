//! Check how the compiler resumes or stops after a lowering decision.
use super::types::Lowering;
use super::types::{ExistentialCheck, PrefixOutCol, PrefixPhysicalCol, PrefixReg};
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};

#[test]
fn only_a_compiled_stage_supplies_a_value() {
    assert_eq!(Option::<u32>::from(Lowering::Compiled(17)), Some(17));
    assert_eq!(Option::<u32>::from(Lowering::Declined), None);
}

#[test]
fn projected_edge_borrows_the_requested_child_without_any_witnesses() {
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from(String::from("child")),
        kind: CellKind::Node,
    }]);
    let chain =
        Option::<ChainState>::from(TreeProjection::Edges(1.into(), &[1.into()], &shape)).unwrap();
    let columns: &[PrefixOutCol] = chain.as_ref();
    let checks: &[ExistentialCheck] = chain.as_ref();
    assert_eq!(
        columns,
        &[PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)]
    );
    assert_eq!(columns.as_ptr(), chain.output_cols.as_ptr());
    assert_eq!(checks.len(), 0);
}
