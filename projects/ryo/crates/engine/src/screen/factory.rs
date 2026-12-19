//! Bind the caller's screening collaborators and allocate an independent preparation scope.

use super::concepts::clause_binding::interface::ClauseBindingServicePort;
use super::concepts::compile::interface::CompileServicePort;
use super::concepts::roots::interface::RootsServicePort;

use super::service::ScreenService;
use crate::screen::concepts::clauses::interface::ClausesServicePort;
use crate::screen::concepts::cost::interface::CostServicePort;
use crate::screen::concepts::exact::interface::ExactServicePort;
use crate::screen::concepts::witness_run::interface::WitnessRunServicePort;
use crate::screen::interface::ScreenServicePort;
use instrumentation::Instruments;

/// Construct one screen for all files of a scan.
pub fn new<P, D, C, W, Compiler, Certificates, I>(
    price: P,
    binder: D,
    clauses: C,
    witness_run: W,
    compiler: Compiler,
    certificates: Certificates,
    instruments: I,
) -> impl ScreenServicePort<Recorder = I>
where
    P: CostServicePort,
    D: ClauseBindingServicePort,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    Compiler: CompileServicePort<Analysis: ExactServicePort>,
    Certificates: RootsServicePort,
    I: Instruments,
{
    ScreenService::new(
        price,
        binder,
        clauses,
        witness_run,
        compiler,
        certificates,
        instruments,
    )
}
