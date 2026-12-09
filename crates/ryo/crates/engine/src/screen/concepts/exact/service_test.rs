//! Tests for exact-certificate derivation.

use super::service::{ExactRowState, build_certificate, field_from_kind};
use super::types::{ExactColumn, ExactField, LocationColumn, RowDerivation, TreeDepth};
use crate::screen::concepts::compile::types::{
    DOMAIN_ANY, DomainId, NEED_EMPTY, RootIndex, ScreenDomain, WitnessProgram,
};
use ryo_table::CellKind;
use ryo_tree::KindBits;

#[test]
fn field_from_kind_maps_location_columns_and_rejects_scalars() {
    assert_eq!(
        field_from_kind(CellKind::File),
        ExactField::Location(LocationColumn::File),
        "File kind maps to LocationColumn::File"
    );
    assert_eq!(
        field_from_kind(CellKind::Node),
        ExactField::Location(LocationColumn::Node),
        "Node kind maps to LocationColumn::Node"
    );
    assert_eq!(
        field_from_kind(CellKind::Span),
        ExactField::Location(LocationColumn::Span),
        "Span kind maps to LocationColumn::Span"
    );
    assert_eq!(
        field_from_kind(CellKind::Symbol),
        ExactField::Other,
        "Symbol kind is not a location column"
    );
}

#[test]
fn build_certificate_requires_non_any_domain_pure_row_and_file_and_span() {
    let mut program = WitnessProgram::empty();
    let kind_dom = DomainId(program.as_ref().domains.len());
    program
        .as_mut()
        .domains
        .push(ScreenDomain::Kind(KindBits::from(2_u16)));
    let uncertified_any = ExactRowState {
        nodes: DOMAIN_ANY,
        guard: NEED_EMPTY,
        columns: vec![
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::File),
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::Span),
            },
        ]
        .into_boxed_slice(),
        derivation: RowDerivation::Pure,
    };
    assert!(
        build_certificate(&program, RootIndex(0_usize), &uncertified_any).is_none(),
        "DOMAIN_ANY must not certify an exact output"
    );

    let certified = ExactRowState {
        nodes: kind_dom,
        guard: NEED_EMPTY,
        columns: vec![
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::File),
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::Node),
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::Span),
            },
        ]
        .into_boxed_slice(),
        derivation: RowDerivation::Pure,
    };
    let cert = build_certificate(&program, RootIndex(0_usize), &certified);
    assert!(
        cert.is_some(),
        "pure depth-zero File/Node/Span row over a constrained domain must certify"
    );
    if let Some(proof) = cert {
        assert_eq!(
            proof.columns.as_ref(),
            &[
                LocationColumn::File,
                LocationColumn::Node,
                LocationColumn::Span
            ],
            "certificate must preserve exact LocationColumn order"
        );
    }
}
