//! Bind the caller's screening collaborators and allocate an independent preparation scope.

use crate::screen::concepts::clauses::interface::ClausesServicePort;
use crate::screen::concepts::cost::interface::CostServicePort;
use crate::screen::concepts::exact::interface::ExactServicePort;
use crate::screen::concepts::witness_run::interface::WitnessRunServicePort;
use crate::screen::interface::ScreenServicePort;
use crate::screen::types::ScreenParts;
use instrumentation::Instruments;
use ryo_operators::CompareServicePort;
use ryo_relations::description::interface::Description;

/// Construct one screen for all files of a scan.
pub(crate) fn new<P, D, C, W, M, A, R, I>(
    parts: ScreenParts<P, D, C, W, M, A, R, I>,
) -> impl ScreenServicePort
where
    P: CostServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    M: CompareServicePort + Send + Sync + 'static,
    A: ExactServicePort + Send + Sync,
    R: Description + Send + Sync,
    I: Instruments,
{
    let ScreenParts {
        price,
        dictionaries,
        clauses,
        witness_run,
        compare,
        exact,
        description,
        instruments,
    } = parts;
    let binder = super::concepts::clauses::service::ClauseBinder::new(dictionaries);
    let compiler = super::concepts::compile::service::WitnessCompiler::new(
        compare,
        exact,
        description,
        instruments.clone(),
    );
    let certificates = super::concepts::roots::service::ExactCertificates::new(instruments.clone());
    super::service::ScreenService::new(
        price,
        binder,
        clauses,
        witness_run,
        compiler,
        certificates,
        instruments,
    )
}
