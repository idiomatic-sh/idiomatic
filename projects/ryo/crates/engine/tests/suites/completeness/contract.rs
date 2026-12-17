//! The selected policy distinguishes a negative right input from a direct read.
use crate::recorder::PointLog;
use crate::subject::selection::interface::SelectionServicePort as _;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::completeness::interface::CompletenessServicePort as _;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_table::table::types::Count;

#[test]
fn public_contract() {
    let log = PointLog::default();
    let (inputs, negative) = crate::completeness_builder::negative(log.clone());
    assert_eq!(negative, OperatorName::Antijoin);
    assert_eq!(log.pair("engine.completeness.sensitivity_of"), (0, 0));
    let policy = crate::subject::factory::new(inputs).completeness();
    assert_eq!(
        policy.sensitivity_of(negative),
        AbsenceSensitivity::WithholdInput(Count::from(1_usize))
    );
    let base = OperatorName::Base;
    assert_eq!(policy.sensitivity_of(base), AbsenceSensitivity::Monotonic);
    assert_eq!(log.pair("engine.completeness.sensitivity_of"), (2, 2));
    log.assert_all_balanced();
}
