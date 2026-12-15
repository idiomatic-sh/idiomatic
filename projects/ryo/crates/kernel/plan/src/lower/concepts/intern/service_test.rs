//! Unit tests for load-wide literal interning, placeholders, and relation remapping.

use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::types::ExpandedFailure;
use crate::lower::concepts::intern::service::{
    StepInterner, failure_to_plan_error, placeholder_value,
};
use crate::lower::errors::PlanError;
use crate::lower::types::SharedPlanData;
use crate::lower::types::{PlanLoweringError, WrittenText};
use ryo_operators::{
    CaptureArguments, CaptureSeparator, OperatorCall, PlanConstant, PlanNumber, StepNumber,
    WholeNumber,
};
use ryo_ryoql::ParameterType;
use ryo_table::table::types::ColumnName;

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
    let owner = StepInterner::new(&log, crate::lower::concepts::canonical::factory::new(&log));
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

#[test]
fn interning_uses_the_injected_normalizer_and_its_recorder() {
    use crate::lower::interface::SelectNormalizationServicePort;
    use ryo_operators::{
        CountMark, ProbeMark, RowCondition, SelectArguments, SelectSource, SelectedColumns,
        SourceAlias,
    };

    struct MarkSelect;
    impl SelectNormalizationServicePort for MarkSelect {
        fn normalize_select(
            &self,
            select: &mut SelectArguments,
            shapes: &[ryo_table::table::schema::Shape],
        ) {
            assert_eq!(shapes, []);
            select.sources[0].alias =
                SourceAlias::Written(ryo_operators::AliasName::from("marked".to_owned()));
        }
    }

    let step = StepNumber::from(0_usize);
    let call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step,
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let mut calls = [call.clone()];
    let mut shared = SharedPlanData::default();
    let log = TestEventLog::default();
    let normalizer_log = TestEventLog::default();
    let normalizer = crate::lower::concepts::canonical::factory::new(&normalizer_log);
    StepInterner::new(&log, normalizer).intern_steps(&mut shared, &mut calls, &[]);
    let point = crate::cases::NORMALIZE_SELECT;
    assert_eq!(count_enters(&normalizer_log.events(), point), 1);
    assert_eq!(count_leaves(&normalizer_log.events(), point), 1);
    assert_eq!(count_enters(&log.events(), point), 0);
    let OperatorCall::Select(executable) = &calls[0] else {
        panic!("expected select")
    };
    assert_eq!(
        executable.sources[0].alias,
        SourceAlias::Written(ryo_operators::AliasName::from("$0".to_owned()))
    );
    calls[0] = call;
    StepInterner::new(&log, MarkSelect).intern_steps(&mut shared, &mut calls, &[]);
    let OperatorCall::Select(marked) = &calls[0] else {
        panic!("expected select")
    };
    assert_eq!(
        marked.sources[0].alias,
        SourceAlias::Written(ryo_operators::AliasName::from("marked".to_owned()))
    );
    assert_eq!(count_enters(&normalizer_log.events(), point), 1);
}
