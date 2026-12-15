//! Bind the caller's screening collaborators and allocate an independent preparation scope.

use super::concepts::{compile::interface::CompileServicePort, roots::interface::RootsServicePort};
use crate::screen::concepts::clauses::interface::ClausesServicePort;
use crate::screen::concepts::cost::interface::CostServicePort;
use crate::screen::concepts::exact::interface::ExactServicePort;
use crate::screen::concepts::witness_run::interface::WitnessRunServicePort;
use crate::screen::interface::ScreenServicePort;
use instrumentation::Instruments;

/// Construct one screen for all files of a scan.
pub(crate) fn new<P, D, C, W, Compiler, Certificates, I>(
    price: P,
    dictionaries: D,
    clauses: C,
    witness_run: W,
    compiler: Compiler,
    certificates: Certificates,
    instruments: I,
) -> impl ScreenServicePort
where
    P: CostServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    Compiler: CompileServicePort<Analysis: ExactServicePort>,
    Certificates: RootsServicePort,
    I: Instruments,
{
    let binder = super::concepts::clauses::service::ClauseBinder::new(dictionaries);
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
