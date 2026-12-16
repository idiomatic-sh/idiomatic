//! Bind the worker's prefix operations.
use super::constants::LAZY_STOP_ANCHOR_LIMIT;
use super::interface::PrefixServicePort;
use super::service::PrefixService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::prefix_eval::interface::PrefixEvalServicePort;
use crate::run::concepts::prefix_materialize::interface::PrefixMaterializeServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;
use crate::run::concepts::prefix_union::interface::PrefixUnionServicePort;
use instrumentation::Instruments;
use ryo_table::table::types::Count;

/// Keep the supplied components for this worker.
pub fn new<I, A, P, U, B>(
    instruments: I,
    scan: A,
    patterns: P,
    tables: U,
    unions: B,
) -> impl PrefixServicePort + ObservationServicePort<Kit = I>
where
    I: Instruments,
    A: PrefixEvalServicePort + Clone + Send + Sync,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
    U: PrefixMaterializeServicePort + Clone + Send + Sync,
    B: PrefixUnionServicePort + Clone + Send + Sync,
{
    PrefixService::new(
        instruments,
        scan,
        patterns,
        tables,
        unions,
        Count::from(LAZY_STOP_ANCHOR_LIMIT),
    )
}
