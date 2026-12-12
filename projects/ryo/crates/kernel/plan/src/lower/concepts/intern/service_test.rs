//! Unit tests for load-wide literal interning, placeholders, and relation remapping.

use crate::expansion::types::ExpandedFailure;
use crate::lower::concepts::intern::service::{
    failure_to_plan_error, intern_steps, placeholder_value,
};
use crate::lower::concepts::intern::types::SharedPlanData;
use crate::lower::errors::PlanError;
use crate::lower::types::{PlanLoweringError, WrittenText};
use ryo_operators::{
    CaptureArguments, CaptureSeparator, OperatorCall, PlanConstant, PlanNumber, StepNumber,
    WholeNumber,
};
use ryo_ryoql::ParameterType;
use ryo_table::ColumnName;

#[test]
fn intern_steps_fills_default_capture_separator_and_placeholders() {
    let mut shared = SharedPlanData::default();
    let mut calls = vec![OperatorCall::Capture(CaptureArguments {
        from: StepNumber::from(0_usize),
        path: ColumnName::from(String::from("path")),
        pattern: ryo_operators::LiteralText::from(String::from("{a}")),
        captures: vec![ColumnName::from(String::from("a"))],
        separator: CaptureSeparator::Unwritten,
    })];
    intern_steps(&mut shared, &mut calls, &[]);
    let OperatorCall::Capture(capture) = &calls[0] else {
        panic!("expected capture call");
    };
    assert!(matches!(
        &capture.separator,
        CaptureSeparator::Written(sep) if sep.as_ref() == "/"
    ));
    assert_eq!(
        placeholder_value(ParameterType::Number),
        PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(0_i64)))
    );
    let err = failure_to_plan_error(&ExpandedFailure::Lowering(PlanLoweringError::UnnamedColumn));
    assert!(matches!(
        err,
        PlanError::Unplanned(PlanLoweringError::UnnamedColumn)
    ));
    assert_eq!(WrittenText::from(String::from("x")).as_ref(), "x");
}
