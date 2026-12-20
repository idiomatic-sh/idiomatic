//! Verify the public planner facts and the authored programs supplied by alternate compilers.
use super::schema::{Check, EmptySymbols, FlatCheck, FlatProj, FlatProjection, ScanExtent};
use crate::compare::types::Scalar;
use crate::kernels::concepts::flat_eval::schema::SelectionFilter;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use ryo_table::table::types::CellKind;
use std::ptr;

#[test]
fn filter_preserves_the_authored_predicate_and_first_source_extent() {
    let select = Selection {
        admission: None,
        candidates: Candidates::Literal {
            column: 2.into(),
            key: 8.into(),
        },
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1.into()),
        values: Vec::new(),
    };
    let full = SelectionFilter::from((&select, 2_usize.into(), None, EmptySymbols::None)).0;
    assert!(ptr::eq(full.authored, &raw const select.candidates));
    assert!(ptr::eq(full.condition, &raw const select.condition));
    assert_eq!(usize::from(full.input_count), 2);
    assert_eq!(full.extent, ScanExtent::Full);
    let filtered =
        SelectionFilter::from((&select, 1_usize.into(), Some(2.into()), EmptySymbols::None)).0;
    assert_eq!(filtered.extent, ScanExtent::Bucket(2.into()));
    assert_eq!(usize::from(filtered.input_count), 1);
}

#[test]
fn only_authored_programs_return_the_original_expression() {
    let scalar = Scalar::Value(CellKind::Flag, 0.into());
    let check = FlatCheck::<()>::from(&scalar);
    let projection = FlatProj::<()>::from(&scalar);
    assert!(ptr::eq(
        Option::<&Scalar>::from(&check).unwrap(),
        &raw const scalar
    ));
    assert!(ptr::eq(
        Option::<&Scalar>::from(&projection).unwrap(),
        &raw const scalar
    ));
    let rejected = FlatCheck::<()>(Check::AlwaysFails);
    let literal = FlatProj::<()>(FlatProjection::Value(0.into()));
    assert!(Option::<&Scalar>::from(&rejected).is_none());
    assert!(Option::<&Scalar>::from(&literal).is_none());
}
