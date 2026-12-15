//! Bind the selected engine component to its caller-supplied inputs.

use crate::cross_file::interface::RuleBudgetServicePort;
use crate::screen::concepts::compact::interface::CompactServicePort;
use crate::screen::concepts::cost::interface::CostServicePort;
use crate::screen::interface::ScreenServicePort;
use crate::screen::types::ScreenParts;
use crate::selection::types::CostInputs;
use crate::{Clauses, ExactAnalysis, WitnessFamily, WitnessRun};
use instrumentation::Instruments;
use ryo_operators::CompareServicePort;
use ryo_relations::description::interface::Description;
use ryo_table::table::types::Count;

/// A typed, single-use engine construction. Only products matching these inputs can be selected.
pub trait SelectionServicePort {
    /// Dependencies supplied to the constructor.
    type Inputs;
    /// Select the unbounded budget with its own recorder.
    fn budget(self) -> impl RuleBudgetServicePort
    where
        Self::Inputs: Instruments;
    /// Select the compactor for reachable screen instructions.
    fn compact(self) -> impl CompactServicePort + Clone
    where
        Self::Inputs: Instruments;
    /// Select the price policy and its caller-supplied compactor.
    fn cost<C, P, I>(self) -> impl CostServicePort
    where
        Self::Inputs: Into<CostInputs<C, P, I>>,
        C: CompactServicePort,
        P: Fn(WitnessFamily) -> Count + Send + Sync,
        I: Instruments;
    /// Construct a screen from the selected preparation and execution policies.
    fn screen<P, D, C, W, M, A, R, I>(self) -> impl ScreenServicePort
    where
        Self::Inputs: Into<ScreenParts<P, D, C, W, M, A, R, I>>,
        P: CostServicePort,
        D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
        C: Clauses,
        W: WitnessRun,
        M: CompareServicePort + Send + Sync + 'static,
        A: ExactAnalysis + Send + Sync,
        R: Description + Send + Sync,
        I: Instruments;
}
