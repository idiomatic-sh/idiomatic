//! Unit tests for load-wide literal interning, placeholders, and relation remapping.

use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::types::ExpandedFailure;
use crate::lower::concepts::intern::service::{
    StepInterner, failure_to_plan_error, placeholder_value,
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
    let log = TestEventLog::default();
    let owner = StepInterner::new(log.clone());
    let point = "ryo_plan::lower::concepts::intern::service::intern_steps";
    assert_eq!(count_enters(&log.events(), point), 0);
    owner.intern_steps(&mut shared, &mut calls, &[]);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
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
