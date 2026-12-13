//! Wire names observed at the run boundary and closed point, count, and outcome mappings for operators.
use crate::compare::types::Function;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::run::types::{OperatorsCount, OperatorsOutcome, OperatorsPoint};
use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Execution of a requested node.
pub(crate) const RUN: OperatorsPoint = OperatorsPoint::Run;

/// Materialization of a supplied relation.
pub(crate) const FILL: OperatorsPoint = OperatorsPoint::Fill;

/// Rows read by one kernel invocation.
pub(crate) const ROWS_IN: OperatorsCount = OperatorsCount::RowsIn;

/// Rows returned by a kernel or a provider.
pub(crate) const ROWS_OUT: OperatorsCount = OperatorsCount::RowsOut;

/// Soft capacity retained in `WorkerStorage::lines` between files (`4096 × 8 B = 32 KiB`).
pub(crate) const SOFT_CAP_LINES: usize = 4_096;

/// Soft byte capacity retained in `WorkerStorage::spelling` between files (`64 KiB`).
pub(crate) const SOFT_CAP_SPELLING_BYTES: usize = 64 * 1024;

/// Soft capacity retained in `WorkerStorage::numbers` between files (`8192 × 4 B = 32 KiB`).
pub(crate) const SOFT_CAP_NUMBERS: usize = 8_192;

/// Soft capacity retained in `WorkerStorage::frame_dirty` between files.
pub(crate) const SOFT_CAP_FRAME_DIRTY: usize = 4_096;

/// Soft capacity retained in graph, worklist, and ordered-DFS scratch structures between files.
pub(crate) const SOFT_CAP_GRAPH: usize = 4_096;

/// Soft vertex capacity retained in `GraphScratch::edges` adjacency structures between files
/// (above the 100k-vertex seeded-closure reuse threshold while bounding runaway outlier graphs).
pub(crate) const SOFT_CAP_GRAPH_EDGES: usize = 131_072;

/// Soft capacity retained per adjacency list bucket inside `GraphScratch` between files.
pub(crate) const SOFT_CAP_GRAPH_ADJ: usize = 256;

/// Soft capacity retained in `WorkerStorage::temporaries` between files.
pub(crate) const SOFT_CAP_TEMPORARIES: usize = 64;

impl From<OperatorsCount> for CountName {
    fn from(count: OperatorsCount) -> Self {
        match count {
            OperatorsCount::RowsIn => const { count_literal(b"rows_in") },
            OperatorsCount::RowsOut => const { count_literal(b"rows_out") },
        }
    }
}

impl From<OperatorsOutcome> for OutcomeName {
    fn from(outcome: OperatorsOutcome) -> Self {
        match outcome {
            OperatorsOutcome::Empty => const { outcome_literal(b"Empty") },
            OperatorsOutcome::Proceed => const { outcome_literal(b"Proceed") },
        }
    }
}

/// Closed prepare-step observation point for a single operator name.
enum PrepareStepPoint {
    /// Prepare-step timing point for one operator.
    Step(OperatorName),
}

impl From<PrepareStepPoint> for PointName {
    fn from(point: PrepareStepPoint) -> Self {
        let PrepareStepPoint::Step(name) = point;
        match name {
            OperatorName::Antijoin => const { point_literal(b"operators.prepare.antijoin") },
            OperatorName::AsOf => const { point_literal(b"operators.prepare.as-of") },
            OperatorName::Axis => const { point_literal(b"operators.prepare.axis") },
            OperatorName::Base => const { point_literal(b"operators.prepare.base") },
            OperatorName::Capture => const { point_literal(b"operators.prepare.capture") },
            OperatorName::Closure => const { point_literal(b"operators.prepare.closure") },
            OperatorName::Cycles => const { point_literal(b"operators.prepare.cycles") },
            OperatorName::Difference => const { point_literal(b"operators.prepare.difference") },
            OperatorName::Extend => const { point_literal(b"operators.prepare.extend") },
            OperatorName::FitsRendered => {
                const { point_literal(b"operators.prepare.fits-rendered") }
            }
            OperatorName::Follow => const { point_literal(b"operators.prepare.follow") },
            OperatorName::GroupCount => const { point_literal(b"operators.prepare.group-count") },
            OperatorName::GroupDigest => const { point_literal(b"operators.prepare.group-digest") },
            OperatorName::GroupMax => const { point_literal(b"operators.prepare.group-max") },
            OperatorName::GroupMin => const { point_literal(b"operators.prepare.group-min") },
            OperatorName::GroupOrdinal => {
                const { point_literal(b"operators.prepare.group-ordinal") }
            }
            OperatorName::Intersection => {
                const { point_literal(b"operators.prepare.intersection") }
            }
            OperatorName::Order => const { point_literal(b"operators.prepare.order") },
            OperatorName::OrderedDfs => const { point_literal(b"operators.prepare.ordered-dfs") },
            OperatorName::OrderedMatch => {
                const { point_literal(b"operators.prepare.ordered-match") }
            }
            OperatorName::Prefixes => const { point_literal(b"operators.prepare.prefixes") },
            OperatorName::Project => const { point_literal(b"operators.prepare.project") },
            OperatorName::Rank => const { point_literal(b"operators.prepare.rank") },
            OperatorName::RenderSyntax => {
                const { point_literal(b"operators.prepare.render-syntax") }
            }
            OperatorName::Replace => const { point_literal(b"operators.prepare.replace") },
            OperatorName::Rows => const { point_literal(b"operators.prepare.rows") },
            OperatorName::Select | OperatorName::Join => {
                const { point_literal(b"operators.prepare.select") }
            }
            OperatorName::SourceMatches => {
                const { point_literal(b"operators.prepare.source-matches") }
            }
            OperatorName::SpanBetween => const { point_literal(b"operators.prepare.span-between") },
            OperatorName::SpanBounds => const { point_literal(b"operators.prepare.span-bounds") },
            OperatorName::SubtreeClass => {
                const { point_literal(b"operators.prepare.subtree-class") }
            }
            OperatorName::Union => const { point_literal(b"operators.prepare.union") },
            OperatorName::Words => const { point_literal(b"operators.prepare.words") },
            OperatorName::Worklist => const { point_literal(b"operators.prepare.worklist") },
        }
    }
}

/// Closed kernel execution observation point for a single operator name.
enum KernelPoint {
    /// Kernel execution timing point for one operator.
    Operation(OperatorName),
}

impl From<KernelPoint> for PointName {
    fn from(point: KernelPoint) -> Self {
        let KernelPoint::Operation(name) = point;
        match name {
            OperatorName::Antijoin => const { point_literal(b"operators.kernel.antijoin") },
            OperatorName::AsOf => const { point_literal(b"operators.kernel.as-of") },
            OperatorName::Axis => const { point_literal(b"operators.kernel.axis") },
            OperatorName::Base => const { point_literal(b"operators.kernel.base") },
            OperatorName::Capture => const { point_literal(b"operators.kernel.capture") },
            OperatorName::Closure => const { point_literal(b"operators.kernel.closure") },
            OperatorName::Cycles => const { point_literal(b"operators.kernel.cycles") },
            OperatorName::Difference => const { point_literal(b"operators.kernel.difference") },
            OperatorName::Extend => const { point_literal(b"operators.kernel.extend") },
            OperatorName::FitsRendered => {
                const { point_literal(b"operators.kernel.fits-rendered") }
            }
            OperatorName::Follow => const { point_literal(b"operators.kernel.follow") },
            OperatorName::GroupCount => const { point_literal(b"operators.kernel.group-count") },
            OperatorName::GroupDigest => const { point_literal(b"operators.kernel.group-digest") },
            OperatorName::GroupMax => const { point_literal(b"operators.kernel.group-max") },
            OperatorName::GroupMin => const { point_literal(b"operators.kernel.group-min") },
            OperatorName::GroupOrdinal => {
                const { point_literal(b"operators.kernel.group-ordinal") }
            }
            OperatorName::Intersection => const { point_literal(b"operators.kernel.intersection") },
            OperatorName::Order => const { point_literal(b"operators.kernel.order") },
            OperatorName::OrderedDfs => const { point_literal(b"operators.kernel.ordered-dfs") },
            OperatorName::OrderedMatch => {
                const { point_literal(b"operators.kernel.ordered-match") }
            }
            OperatorName::Prefixes => const { point_literal(b"operators.kernel.prefixes") },
            OperatorName::Project => const { point_literal(b"operators.kernel.project") },
            OperatorName::Rank => const { point_literal(b"operators.kernel.rank") },
            OperatorName::RenderSyntax => {
                const { point_literal(b"operators.kernel.render-syntax") }
            }
            OperatorName::Replace => const { point_literal(b"operators.kernel.replace") },
            OperatorName::Rows => const { point_literal(b"operators.kernel.rows") },
            OperatorName::Select | OperatorName::Join => {
                const { point_literal(b"operators.kernel.select") }
            }
            OperatorName::SourceMatches => {
                const { point_literal(b"operators.kernel.source-matches") }
            }
            OperatorName::SpanBetween => const { point_literal(b"operators.kernel.span-between") },
            OperatorName::SpanBounds => const { point_literal(b"operators.kernel.span-bounds") },
            OperatorName::SubtreeClass => {
                const { point_literal(b"operators.kernel.subtree-class") }
            }
            OperatorName::Union => const { point_literal(b"operators.kernel.union") },
            OperatorName::Words => const { point_literal(b"operators.kernel.words") },
            OperatorName::Worklist => const { point_literal(b"operators.kernel.worklist") },
        }
    }
}

/// Closed scalar-function bind observation point.
enum BindPoint {
    /// Bind timing point for one scalar function.
    Function(Function),
}

impl From<BindPoint> for PointName {
    fn from(point: BindPoint) -> Self {
        let BindPoint::Function(function) = point;
        match function {
            Function::Camel => const { point_literal(b"operators.compare.bind.camel") },
            Function::Concat => const { point_literal(b"operators.compare.bind.concat") },
            Function::EndsWith => const { point_literal(b"operators.compare.bind.ends_with") },
            Function::FloatTextGreaterOrEqual => {
                const { point_literal(b"operators.compare.bind.float_text_gte") }
            }
            Function::GlobAny => const { point_literal(b"operators.compare.bind.glob_any") },
            Function::IntegerSuccessor => {
                const { point_literal(b"operators.compare.bind.integer_successor") }
            }
            Function::Kebab => const { point_literal(b"operators.compare.bind.kebab") },
            Function::Lower => const { point_literal(b"operators.compare.bind.lower") },
            Function::Matches => const { point_literal(b"operators.compare.bind.matches") },
            Function::NaturalLess => const { point_literal(b"operators.compare.bind.natural_lt") },
            Function::NumericGreaterOrEqual => {
                const { point_literal(b"operators.compare.bind.numeric_gte") }
            }
            Function::Pascal => const { point_literal(b"operators.compare.bind.pascal") },
            Function::Snake => const { point_literal(b"operators.compare.bind.snake") },
            Function::StartsWith => const { point_literal(b"operators.compare.bind.starts_with") },
        }
    }
}

impl From<OperatorsPoint> for PointName {
    fn from(point: OperatorsPoint) -> Self {
        match point {
            OperatorsPoint::Prepare => const { point_literal(b"operators.prepare") },
            OperatorsPoint::PrepareStep(name) => PrepareStepPoint::Step(name).into(),
            OperatorsPoint::Bind(function) => BindPoint::Function(function).into(),
            OperatorsPoint::Shape => const { point_literal(b"operators.catalog.shape") },
            OperatorsPoint::WorkerOpen => const { point_literal(b"operators.worker.open") },
            OperatorsPoint::Run => const { point_literal(b"operators.run") },
            OperatorsPoint::Stop => const { point_literal(b"operators.stop") },
            OperatorsPoint::Fill => const { point_literal(b"operators.fill") },
            OperatorsPoint::Kernel(name) => KernelPoint::Operation(name).into(),
            OperatorsPoint::Probe => const { point_literal(b"operators.kernel.antijoin.probe") },
            OperatorsPoint::Band => const { point_literal(b"operators.kernel.select.band") },
            OperatorsPoint::Adjacency => {
                const { point_literal(b"operators.kernel.closure.adjacency") }
            }
            OperatorsPoint::Render => const { point_literal(b"operators.render") },
        }
    }
}

impl From<super::types::SlotReplacement> for OutcomeName {
    fn from(replacement: super::types::SlotReplacement) -> Self {
        use super::types::SlotReplacement;
        match replacement {
            SlotReplacement::FirstWrite => const { outcome_literal(b"FirstWrite") },
            SlotReplacement::Overwritten => const { outcome_literal(b"Overwritten") },
        }
    }
}
