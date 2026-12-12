//! Recognize eligible native keys and preserve the archived declined forms.
#![cfg(test)]
use super::super::TREE_PROBE;
use crate::compare::types::Scalar;
use crate::run::concepts::native_keyed::schema::Probe;
use crate::run::concepts::native_keyed::service::lookup;
use crate::{Comparator, TreeForm};
use ryo_table::CellKind;

const OWNER: &str = "crates/ryo/crates/derived/src/domain/native/service_test.rs";

fn equal(driver: u32, native: u32, kind: CellKind) -> Scalar {
    Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), driver.into(), kind)),
        Box::new(Scalar::Column(1.into(), native.into(), kind)),
    )
}

#[test]
fn domain_native_service_test_succeeds() {
    use crate::cases::check;
    let span = equal(2, 4, CellKind::Span);
    check(
        OWNER,
        "the_span_column_of_the_elements_is_a_span_lookup",
        &Some(Probe::Span {
            span: 2.into(),
            file: None,
        }),
        &lookup(TreeForm::Elements, &span, 1_usize.into(), &[]),
    );
    check(
        TREE_PROBE,
        "a_span_key_keeps_its_index",
        &Some(Probe::Span {
            span: 2.into(),
            file: None,
        }),
        &lookup(TreeForm::Elements, &span, 1_usize.into(), &[]),
    );
    let node = equal(2, 0, CellKind::Node);
    check(
        OWNER,
        "the_node_column_is_a_node_lookup",
        &Some(Probe::Parent(2.into())),
        &lookup(TreeForm::Edges, &node, 1_usize.into(), &[]),
    );
    let file_span = Scalar::And(
        Box::new(equal(0, 3, CellKind::File)),
        Box::new(equal(1, 4, CellKind::Span)),
    );
    check(
        OWNER,
        "the_file_and_stretch_columns_are_a_stretch_lookup",
        &Some(Probe::Span {
            file: Some(0.into()),
            span: 1.into(),
        }),
        &lookup(TreeForm::Elements, &file_span, 1_usize.into(), &[]),
    );
    let span_file = Scalar::And(
        Box::new(equal(0, 4, CellKind::Span)),
        Box::new(equal(1, 3, CellKind::File)),
    );
    check(
        OWNER,
        "the_stretch_and_file_columns_are_a_stretch_lookup_of_the_left_file_and_stretch",
        &Some(Probe::Span {
            file: Some(1.into()),
            span: 0.into(),
        }),
        &lookup(TreeForm::Elements, &span_file, 1_usize.into(), &[]),
    );
    let ordinary = Scalar::And(
        Box::new(equal(0, 0, CellKind::Node)),
        Box::new(equal(1, 1, CellKind::Node)),
    );
    check(
        OWNER,
        "an_unsupported_shape_declines_without_a_fault",
        &Some(Probe::Element(1.into())),
        &lookup(TreeForm::Edges, &ordinary, 1_usize.into(), &[]),
    );
}

/// The retired derived dispatcher probed two numeric columns against Edges: no native lookup.
#[test]
fn original_unsupported_compound_edge_key() {
    let both = Scalar::And(
        Box::new(equal(0, 0, CellKind::Number)),
        Box::new(equal(1, 1, CellKind::Number)),
    );
    let control = equal(0, 0, CellKind::Node);
    assert_eq!(
        lookup(TreeForm::Edges, &control, 1_usize.into(), &[]),
        Some(Probe::Parent(0.into()))
    );
    for (label, tail, expected) in [
        (
            "an_ordered_probe_keeps_its_index",
            Scalar::Compare(
                Comparator::Greater,
                Box::new(Scalar::Column(0.into(), 2.into(), CellKind::Number)),
                Box::new(Scalar::Column(1.into(), 2.into(), CellKind::Number)),
            ),
            Some(Probe::Parent(0.into())),
        ),
        (
            "a_fallible_right_filter_keeps_its_index",
            Scalar::Call(
                crate::Function::Matches,
                vec![
                    Scalar::Column(1.into(), 3.into(), CellKind::Symbol),
                    Scalar::Value(CellKind::Symbol, 1.into()),
                ],
            ),
            None,
        ),
    ] {
        let condition = Scalar::And(Box::new(equal(0, 0, CellKind::Node)), Box::new(tail));
        crate::cases::check(
            TREE_PROBE,
            label,
            &expected,
            &lookup(TreeForm::Edges, &condition, 1_usize.into(), &[]),
        );
    }
    for origin in [
        "crates/ryo/crates/derived/src/domain/dispatch/service_test.rs",
        "crates/ryo/crates/derived/src/inbound/use_cases/build/use_case_test.rs",
    ] {
        crate::cases::check(
            origin,
            "an_unsupported_native_shape_declines",
            &None,
            &lookup(TreeForm::Edges, &both, 1_usize.into(), &[]),
        );
    }
    let span = equal(0, 4, CellKind::Span);
    crate::cases::check(
        "crates/ryo/crates/derived/src/domain/contract/types/derived_payload/value_test.rs",
        "a_native_payload_reports_no_order",
        &Some(Probe::Span {
            span: 0.into(),
            file: None,
        }),
        &lookup(TreeForm::Elements, &span, 1_usize.into(), &[]),
    );
}
