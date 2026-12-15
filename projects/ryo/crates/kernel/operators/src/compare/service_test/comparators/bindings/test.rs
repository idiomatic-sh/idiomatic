//! Original refusal and missing-word outcomes at the typed scalar boundary.
#![cfg(test)]
use super::super::fixtures::Worker;
use super::super::test;
use super::super::test::Cell::{Text, Whole};
use crate::compare::concepts::binding::service_test::PureBinder;
use crate::compare::service_test::comparators::fixtures::PureComparison;
use crate::compare::types::Comparator::{Equal, NotEqual};
use crate::compare::types::Function;
use crate::compare::types::FunctionItems;
use crate::compare::types::PlanConstant;
use crate::compare::types::PlanExpression;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Off;
use ryo_table::table::types::CellKind;
use std::sync::Arc;

/// Unbound query parameters and a collection supplied as a scalar fail during binding.
#[test]
fn rejects_absent_and_list_comparison_operands() {
    const SERVICE: &str = "crates/ryo/crates/operators/src/domain/comparing/service_test.rs";
    const OPERANDS: &str = "crates/ryo/crates/operators/src/domain/operands/service_test.rs";
    const NUMERIC: &str = "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/numeric/item_test.rs";
    let mut worker = Worker::empty(ryo_symbols::factory::new(Off));
    for (source, name, literal) in [
        (
            SERVICE,
            "an_unbound_parameter_is_refused",
            PlanConstant::Absent,
        ),
        (
            SERVICE,
            "a_parameter_bound_to_sets_of_text_is_refused",
            PlanConstant::List(vec![]),
        ),
        (
            OPERANDS,
            "a_parameter_nothing_is_bound_to_is_refused",
            PlanConstant::Absent,
        ),
        (
            OPERANDS,
            "a_parameter_bound_to_sets_of_text_is_refused",
            PlanConstant::List(vec![]),
        ),
        (
            NUMERIC,
            "a_list_of_numbers_fails",
            PlanConstant::List(vec![]),
        ),
    ] {
        let result = PureBinder::new(
            ryo_symbols::factory::new(Off),
            crate::compare::factory::new(FunctionItems, crate::builder::globs(&Off), Off),
        )
        .bind_pure(
            &PlanExpression::Literal(literal),
            &[],
            std::iter::empty(),
            worker.symbols(),
            &mut None,
        );
        crate::cases::check(
            source,
            name,
            &true,
            &matches!(result, Err(OperatorFault::WrongBinding)),
        );
    }
}

#[test]
fn an_unlocated_span_keeps_the_executor_text_coercion() {
    const AFFIX: &str = "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/affix/item_test.rs";
    const NUMERIC: &str = "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/numeric/item_test.rs";
    let mut worker = Worker::empty(ryo_symbols::factory::new(Off));
    let absent = || Scalar::Value(CellKind::Span, u64::MAX.into());
    let cases = [
        (
            AFFIX,
            "a_side_that_is_not_text_does_not_match",
            Function::StartsWith,
            absent(),
            test::operand(Text(""), &mut worker),
            true,
        ),
        (
            AFFIX,
            "a_prefix_that_is_not_text_does_not_match",
            Function::EndsWith,
            test::operand(Text("Todos"), &mut worker),
            absent(),
            true,
        ),
        (
            NUMERIC,
            "an_unlocated_cell_fails",
            Function::NumericGreaterOrEqual,
            absent(),
            test::operand(Whole(0), &mut worker),
            false,
        ),
    ];
    for (source, name, function, left, right, expected) in cases {
        crate::cases::check(
            source,
            name,
            &expected,
            &test::verdict(&Scalar::Call(function, vec![left, right]), &mut worker),
        );
    }
}

/// A missing symbol is rendered through the public lookup contract before applying the function.
#[test]
fn checks_the_four_unknown_name_comparisons() {
    let mut worker = Worker::empty(ryo_symbols::factory::new(Off));
    let snake = || {
        Scalar::Call(
            Function::Snake,
            vec![Scalar::Value(CellKind::Symbol, 99.into())],
        )
    };
    let results = [
        test::verdict(
            &Scalar::Compare(
                Equal,
                Box::new(snake()),
                Box::new(test::operand(Text(""), &mut worker)),
            ),
            &mut worker,
        ),
        test::verdict(
            &Scalar::Compare(
                NotEqual,
                Box::new(snake()),
                Box::new(test::operand(Text(""), &mut worker)),
            ),
            &mut worker,
        ),
        test::verdict(
            &Scalar::Call(
                Function::StartsWith,
                vec![snake(), test::operand(Text(""), &mut worker)],
            ),
            &mut worker,
        ),
        test::verdict(
            &Scalar::Call(
                Function::EndsWith,
                vec![snake(), test::operand(Text(""), &mut worker)],
            ),
            &mut worker,
        ),
    ];
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/comparing/service_test.rs",
        "a_function_of_a_name_whose_text_is_not_held_matches_no_text",
        &[true, false, true, true],
        &results,
    );
}

/// A stored regex diagnostic is reached only after its subject has been read.
#[test]
fn an_earlier_missing_operand_precedes_a_rejected_literal() {
    let predicate = Scalar::RejectedPattern(
        "[".to_owned().into(),
        Arc::new("unclosed class".to_owned().into()),
        vec![Scalar::Column(0.into(), 0.into(), CellKind::Symbol)],
    );
    assert_eq!(
        PureComparison(crate::compare::factory::new(
            FunctionItems,
            crate::builder::globs(&Off),
            Off
        ))
        .selected_pure::<super::super::fixtures::Unread>(
            &predicate,
            &[],
            &[],
            &mut Worker::empty(ryo_symbols::factory::new(Off)),
        ),
        Err(OperatorFault::MissingInput)
    );
}
