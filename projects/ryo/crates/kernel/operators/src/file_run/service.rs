//! Requests on a worker whose input and resource ports have already been chosen.
use super::interface::{FileRunServicePort, FileSessionServicePort};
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
/// Retain one policy per worker and borrow it for each active request.
pub(super) struct FileRunService<I, D = ()> {
    /// Observer or a borrow of the selected policy.
    policy: I,
    /// Driver holding the exclusive frame and paired file ports.
    demand: D,
}
impl<I: Instruments> FileRunService<I> {
    /// Install the outer recorder before binding a driver demand.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            policy: instruments,
            demand: (),
        }
    }
}
impl<I: Instruments> FileRunServicePort for FileRunService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.policy
    }
    type Session<'a, D>
        = FileRunService<&'a Self, D>
    where
        Self: 'a,
        D: FileSessionServicePort + 'a;
}
impl<P, D> From<(P, D)> for FileRunService<P, D> {
    fn from((policy, demand): (P, D)) -> Self {
        Self { policy, demand }
    }
}
impl<P: FileRunServicePort, D: FileSessionServicePort> FileSessionServicePort
    for FileRunService<&P, D>
{
    type Table = D::Table;
    fn run(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Result<(), OperatorFault> {
        let start = self
            .policy
            .observer()
            .enter(OperatorsPoint::WorkerRun.into());
        let answer = self.demand.run(program, node);
        self.policy.observer().leave(start, &[]);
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
