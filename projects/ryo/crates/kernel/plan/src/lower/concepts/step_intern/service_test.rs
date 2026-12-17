//! Unit tests for load-wide literal interning, placeholders, and relation remapping.

use super::interface::StepInternServicePort;
use crate::cases::TestEventLog;
use crate::cases::count_enters;
use crate::cases::count_leaves;
use crate::expansion::types::ExpandedFailure;
use crate::lower::concepts::canonical::interface::SelectNormalizationServicePort;
use crate::lower::errors::PlanError;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::lower::types::SharedPlanData;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CaptureSeparator;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::CaptureArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

#[test]
fn intern_steps_fills_default_capture_separator_and_placeholders() {
    let log = TestEventLog::default();
    check(
        &super::factory::new(
            log.clone(),
            crate::lower::concepts::canonical::factory::new(log.clone()),
        ),
        &log,
    );
}
fn check(owner: &impl StepInternServicePort, log: &TestEventLog) {
    let mut shared = SharedPlanData::default();
    let mut calls = vec![OperatorCall::Capture(CaptureArguments {
        from: StepNumber::from(0_usize),
        path: ColumnName::from(String::from("path")),
        pattern: ryo_operators::compare::types::LiteralText::from(String::from("{a}")),
        captures: vec![ColumnName::from(String::from("a"))],
        separator: CaptureSeparator::Unwritten,
    })];

    let point = "ryo_plan::lower::concepts::step_intern::service::intern_steps";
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
    let err =
        owner.failure_to_plan_error(&ExpandedFailure::Lowering(PlanLoweringError::UnnamedColumn));
    assert!(matches!(
        err,
        PlanError::Unplanned(PlanLoweringError::UnnamedColumn)
    ));
    assert_eq!(WrittenText::from(String::from("x")).as_ref(), "x");
}

#[test]
fn interning_uses_the_injected_normalizer_and_its_recorder() {
    struct MarkSelect;
    impl SelectNormalizationServicePort for MarkSelect {
        fn normalize_select(&self, select: &mut SelectArguments, shapes: &[Shape]) {
            assert_eq!(shapes, []);
            select.sources[0].alias = SourceAlias::Written(AliasName::from("marked".to_owned()));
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
    let normalizer = crate::lower::concepts::canonical::factory::new(normalizer_log.clone());
    super::factory::new(log.clone(), normalizer).intern_steps(&mut shared, &mut calls, &[]);
    let point = crate::cases::NORMALIZE_SELECT;
    assert_eq!(count_enters(&normalizer_log.events(), point), 1);
    assert_eq!(count_leaves(&normalizer_log.events(), point), 1);
    assert_eq!(count_enters(&log.events(), point), 0);
    let OperatorCall::Select(executable) = &calls[0] else {
        panic!("expected select")
    };
    assert_eq!(
        executable.sources[0].alias,
        SourceAlias::Written(AliasName::from("$0".to_owned()))
    );
    calls[0] = call;
    super::factory::new(log.clone(), MarkSelect).intern_steps(&mut shared, &mut calls, &[]);
    let OperatorCall::Select(marked) = &calls[0] else {
        panic!("expected select")
    };
    assert_eq!(
        marked.sources[0].alias,
        SourceAlias::Written(AliasName::from("marked".to_owned()))
    );
    assert_eq!(count_enters(&normalizer_log.events(), point), 1);
}
