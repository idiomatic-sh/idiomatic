//! Requests on a worker whose input and resource ports have already been chosen.
use crate::file_run::interface::FileRunServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixResolution;
use crate::prepare::types::PreparedProgram;
use crate::run::types::NodeTable;
use crate::run::types::OperatorsPoint;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use instrumentation::Instruments;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::Presence;
/// One outer worker recorder and one driver session, both selected before any file operation.
pub(crate) struct FileRunService<'a, I, D> {
    /// The worker's entry recorder, distinct from the driver's nested operation recorder.
    instruments: &'a I,
    /// Holds the exclusive frame and both file providers across requests.
    demand: D,
}
impl<'a, I: Instruments, D> FileRunService<'a, I, D> {
    /// Keep the original recorder for the outer run span.
    pub(crate) const fn new(instruments: &'a I, demand: D) -> Self {
        Self {
            instruments,
            demand,
        }
    }
}
impl<I: Instruments, D: FileRunServicePort> FileRunServicePort for FileRunService<'_, I, D> {
    type Table = D::Table;
    fn run(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Result<(), OperatorFault> {
        let start = self.instruments.enter(OperatorsPoint::WorkerRun.into());
        let answer = self.demand.run(program, node);
        self.instruments.leave(start, &[]);
        answer
    }
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
    ) -> Result<(), OperatorFault> {
        self.demand.as_of_excluding(program, node, excluded_files)
    }
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer {
        self.demand.stopped(program, node)
    }
    fn is_known_empty(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence {
        self.demand.is_known_empty(program, node)
    }
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<Self::Table>>, OperatorFault> {
        self.demand.try_materialize(program, node)
    }
}
