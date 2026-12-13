//! Verify closed wire-name conversions for operator points, counts, and outcomes.
use super::constants::{FILL, ROWS_IN, ROWS_OUT, RUN};
use crate::compare::types::Function;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::run::types::{OperatorsOutcome, OperatorsPoint};
use instrumentation::{CountName, OutcomeName, PointName};

#[test]
fn converts_operator_points_counts_and_outcomes_to_wire_names() {
    assert_eq!(<&str>::from(CountName::from(ROWS_IN)), "rows_in");
    assert_eq!(<&str>::from(CountName::from(ROWS_OUT)), "rows_out");
    assert_eq!(
        <&str>::from(OutcomeName::from(OperatorsOutcome::Empty)),
        "Empty"
    );
    assert_eq!(
        <&str>::from(OutcomeName::from(OperatorsOutcome::Proceed)),
        "Proceed"
    );
    assert_eq!(<&str>::from(PointName::from(RUN)), "operators.run");
    assert_eq!(
        <&str>::from(PointName::from(OperatorsPoint::WorkerOpen)),
        "operators.worker.open"
    );
    assert_eq!(<&str>::from(PointName::from(FILL)), "operators.fill");
    assert_eq!(
        <&str>::from(PointName::from(OperatorsPoint::Prepare)),
        "operators.prepare"
    );
    assert_eq!(
        <&str>::from(PointName::from(OperatorsPoint::PrepareStep(
            OperatorName::Join
        ))),
        "operators.prepare.select"
    );
    assert_eq!(
        <&str>::from(PointName::from(OperatorsPoint::Bind(Function::Matches))),
        "operators.compare.bind.matches"
    );
    assert_eq!(
        <&str>::from(PointName::from(OperatorsPoint::Kernel(
            OperatorName::OrderedMatch
        ))),
        "operators.kernel.ordered-match"
    );
    assert_eq!(
        <&str>::from(PointName::from(OperatorsPoint::Render)),
        "operators.render"
    );
}
