//! Compare the authentic first-use operator vocabulary for each fully linked program.
use super::check::{Input, checked, restore};
use instrumentation::{Instruments, Off};
use ryo_operators::{OperatorCatalog as _, operator_catalog::service::OperatorCatalogService};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{Check as _, QuerySourceId, QuerySummary};
use std::marker::PhantomData;
/// Replay public operator names obtained from the linked operation descriptors.
pub(crate) struct OperationShapesReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for OperationShapesReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.operation_shapes");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<(QuerySourceId, QuerySummary), ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "operation_shapes")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        checked(state)
            .into_iter()
            .map(|result| {
                result.map(|query| {
                    let summary = state.checker.summary(&query);
                    (query.source, summary)
                })
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let catalog = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
        let found = actual
            .into_iter()
            .map(|result| {
                result.map_or_else(
                    |error| error.to_string(),
                    |(id, summary)| {
                        format!(
                            "operation_shapes\t{id}\t{}",
                            summary
                                .operators
                                .iter()
                                .map(|&op| <&str>::from(catalog.word(op)))
                                .collect::<Vec<_>>()
                                .join(",")
                        )
                    },
                )
            })
            .collect::<Vec<_>>();
        super::check::matches_rows(checks, "first-use-operator-roles", expected, &found);
    }
}

/// Time the first-use walk over one complete linked program.
pub(crate) struct FirstUseReplay;
impl ReplayCase<ryo_replay::RecordingKit> for FirstUseReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.first-use");
    type Prepared = Input<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<(QuerySourceId, QuerySummary), ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::check::primary(
            capture,
            kit.at_point("ryo_ryoql::operation_shapes::service::operators_used"),
            "operation_shapes",
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        OperationShapesReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        OperationShapesReplay::<ryo_replay::ComponentKit>::verify(expected, actual, checks);
    }
}
