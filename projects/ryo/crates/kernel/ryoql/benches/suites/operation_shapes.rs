//! Compare the authentic first-use operator vocabulary for each fully linked program.
use super::check;
use super::check::Input;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as _;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::QuerySummary;
use ryo_ryoql::query_tokens::types::QuerySourceId;

/// Replay public operator names obtained from the linked operation descriptors.
pub(crate) struct OperationShapesReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for OperationShapesReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.operation_shapes");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<(QuerySourceId, QuerySummary), CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "operation_shapes")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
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
        let catalog = check::operators(Off);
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
        check::matches_rows(checks, "first-use-operator-roles", expected, &found);
    }
}

/// Time the first-use walk over one complete linked program.
pub(crate) struct FirstUseReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for FirstUseReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.first-use");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<(QuerySourceId, QuerySummary), CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::primary(capture, kit, "operation_shapes")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <OperationShapesReplay as ReplayCase<K, I>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <OperationShapesReplay as ReplayCase<K, I>>::verify(expected, actual, checks);
    }
}
