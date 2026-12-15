//! Decode named and positional rows in the requested column order.
use crate::builder;
use crate::fixtures::PackInput;
use crate::suites::expansion as packs;
use ryo_operators::OperatorCall;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::expansion::service as expansion;
use ryo_plan::expansion::types::ExpandedPack;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Decode named and positional rows in the requested column order.
pub(crate) struct ConstantRowsReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for ConstantRowsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.constant-rows");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        packs::prepare_control(capture, "controls/rows.ryoql", "CONSTANT-ROW\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        packs::expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let ([_], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let [OperatorCall::Rows(rows)] = expansion::calls(&actual.steps)
        {
            let args = ryo_operators::operator_catalog::service::arguments(rows);
            let columns = args
                .columns
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",");
            for row in &args.rows {
                let cells = row
                    .cells
                    .iter()
                    .map(AsRef::as_ref)
                    .collect::<Vec<_>>()
                    .join(",");
                found.push(format!("CONSTANT-ROW\tcolumns={columns}\tcells={cells}"));
            }
        }
        builder::matches_rows(checks, "ordered-cells", expected, &found);
    }
}
