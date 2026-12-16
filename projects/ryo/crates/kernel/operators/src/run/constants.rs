//! Wire names observed at the run boundary and closed point, count, and outcome mappings for operators.
use super::schema::SlotReplacement;
use crate::compare::types::Function;
use crate::operator_catalog::types::OperatorName;
use crate::run::types::{OperatorsCount, OperatorsOutcome, OperatorsPoint};
use instrumentation::{self as timing, CountName, OutcomeName, PointName};

/// Execution of a requested node.
pub(crate) const RUN: OperatorsPoint = OperatorsPoint::Run;

/// Materialization of a supplied relation.
pub(crate) const FILL: OperatorsPoint = OperatorsPoint::Fill;

/// Rows read by one kernel invocation.
pub(crate) const ROWS_IN: OperatorsCount = OperatorsCount::RowsIn;

/// Rows returned by a kernel or a provider.
pub(crate) const ROWS_OUT: OperatorsCount = OperatorsCount::RowsOut;

/// Maximum distinct-row slot capacity retained between calls (16384 × 16B = 256 KiB).
pub(crate) const SOFT_CAP_DISTINCT_SLOTS: usize = 16_384;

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
            OperatorsCount::RowsIn => const { timing::count_literal(b"rows_in") },
            OperatorsCount::RowsOut => const { timing::count_literal(b"rows_out") },
        }
    }
}

impl From<OperatorsOutcome> for OutcomeName {
    fn from(outcome: OperatorsOutcome) -> Self {
        match outcome {
            OperatorsOutcome::Empty => const { timing::outcome_literal(b"Empty") },
            OperatorsOutcome::Proceed => const { timing::outcome_literal(b"Proceed") },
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
            OperatorName::Antijoin => {
                const { timing::point_literal(b"operators.prepare.antijoin") }
            }
            OperatorName::AsOf => const { timing::point_literal(b"operators.prepare.as-of") },
            OperatorName::Axis => const { timing::point_literal(b"operators.prepare.axis") },
            OperatorName::Base => const { timing::point_literal(b"operators.prepare.base") },
            OperatorName::Capture => const { timing::point_literal(b"operators.prepare.capture") },
            OperatorName::Closure => const { timing::point_literal(b"operators.prepare.closure") },
            OperatorName::Cycles => const { timing::point_literal(b"operators.prepare.cycles") },
            OperatorName::Difference => {
                const { timing::point_literal(b"operators.prepare.difference") }
            }
            OperatorName::Extend => const { timing::point_literal(b"operators.prepare.extend") },
            OperatorName::FitsRendered => {
                const { timing::point_literal(b"operators.prepare.fits-rendered") }
            }
            OperatorName::Follow => const { timing::point_literal(b"operators.prepare.follow") },
            OperatorName::GroupCount => {
                const { timing::point_literal(b"operators.prepare.group-count") }
            }
            OperatorName::GroupDigest => {
                const { timing::point_literal(b"operators.prepare.group-digest") }
            }
            OperatorName::GroupMax => {
                const { timing::point_literal(b"operators.prepare.group-max") }
            }
            OperatorName::GroupMin => {
                const { timing::point_literal(b"operators.prepare.group-min") }
            }
            OperatorName::GroupOrdinal => {
                const { timing::point_literal(b"operators.prepare.group-ordinal") }
            }
            OperatorName::Intersection => {
                const { timing::point_literal(b"operators.prepare.intersection") }
            }
            OperatorName::Order => const { timing::point_literal(b"operators.prepare.order") },
            OperatorName::OrderedDfs => {
                const { timing::point_literal(b"operators.prepare.ordered-dfs") }
            }
            OperatorName::OrderedMatch => {
                const { timing::point_literal(b"operators.prepare.ordered-match") }
            }
            OperatorName::Prefixes => {
                const { timing::point_literal(b"operators.prepare.prefixes") }
            }
            OperatorName::Project => const { timing::point_literal(b"operators.prepare.project") },
            OperatorName::Rank => const { timing::point_literal(b"operators.prepare.rank") },
            OperatorName::RenderSyntax => {
                const { timing::point_literal(b"operators.prepare.render-syntax") }
            }
            OperatorName::Replace => const { timing::point_literal(b"operators.prepare.replace") },
            OperatorName::Rows => const { timing::point_literal(b"operators.prepare.rows") },
            OperatorName::Select | OperatorName::Join => {
                const { timing::point_literal(b"operators.prepare.select") }
            }
            OperatorName::SourceMatches => {
                const { timing::point_literal(b"operators.prepare.source-matches") }
            }
            OperatorName::SpanBetween => {
                const { timing::point_literal(b"operators.prepare.span-between") }
            }
            OperatorName::SpanBounds => {
                const { timing::point_literal(b"operators.prepare.span-bounds") }
            }
            OperatorName::SubtreeClass => {
                const { timing::point_literal(b"operators.prepare.subtree-class") }
            }
            OperatorName::Union => const { timing::point_literal(b"operators.prepare.union") },
            OperatorName::Words => const { timing::point_literal(b"operators.prepare.words") },
            OperatorName::Worklist => {
                const { timing::point_literal(b"operators.prepare.worklist") }
            }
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
            OperatorName::Antijoin => const { timing::point_literal(b"operators.kernel.antijoin") },
            OperatorName::AsOf => const { timing::point_literal(b"operators.kernel.as-of") },
            OperatorName::Axis => const { timing::point_literal(b"operators.kernel.axis") },
            OperatorName::Base => const { timing::point_literal(b"operators.kernel.base") },
            OperatorName::Capture => const { timing::point_literal(b"operators.kernel.capture") },
            OperatorName::Closure => const { timing::point_literal(b"operators.kernel.closure") },
            OperatorName::Cycles => const { timing::point_literal(b"operators.kernel.cycles") },
            OperatorName::Difference => {
                const { timing::point_literal(b"operators.kernel.difference") }
            }
            OperatorName::Extend => const { timing::point_literal(b"operators.kernel.extend") },
            OperatorName::FitsRendered => {
                const { timing::point_literal(b"operators.kernel.fits-rendered") }
            }
            OperatorName::Follow => const { timing::point_literal(b"operators.kernel.follow") },
            OperatorName::GroupCount => {
                const { timing::point_literal(b"operators.kernel.group-count") }
            }
            OperatorName::GroupDigest => {
                const { timing::point_literal(b"operators.kernel.group-digest") }
            }
            OperatorName::GroupMax => {
                const { timing::point_literal(b"operators.kernel.group-max") }
            }
            OperatorName::GroupMin => {
                const { timing::point_literal(b"operators.kernel.group-min") }
            }
            OperatorName::GroupOrdinal => {
                const { timing::point_literal(b"operators.kernel.group-ordinal") }
            }
            OperatorName::Intersection => {
                const { timing::point_literal(b"operators.kernel.intersection") }
            }
            OperatorName::Order => const { timing::point_literal(b"operators.kernel.order") },
            OperatorName::OrderedDfs => {
                const { timing::point_literal(b"operators.kernel.ordered-dfs") }
            }
            OperatorName::OrderedMatch => {
                const { timing::point_literal(b"operators.kernel.ordered-match") }
            }
            OperatorName::Prefixes => const { timing::point_literal(b"operators.kernel.prefixes") },
            OperatorName::Project => const { timing::point_literal(b"operators.kernel.project") },
            OperatorName::Rank => const { timing::point_literal(b"operators.kernel.rank") },
            OperatorName::RenderSyntax => {
                const { timing::point_literal(b"operators.kernel.render-syntax") }
            }
            OperatorName::Replace => const { timing::point_literal(b"operators.kernel.replace") },
            OperatorName::Rows => const { timing::point_literal(b"operators.kernel.rows") },
            OperatorName::Select | OperatorName::Join => {
                const { timing::point_literal(b"operators.kernel.select") }
            }
            OperatorName::SourceMatches => {
                const { timing::point_literal(b"operators.kernel.source-matches") }
            }
            OperatorName::SpanBetween => {
                const { timing::point_literal(b"operators.kernel.span-between") }
            }
            OperatorName::SpanBounds => {
                const { timing::point_literal(b"operators.kernel.span-bounds") }
            }
            OperatorName::SubtreeClass => {
                const { timing::point_literal(b"operators.kernel.subtree-class") }
            }
            OperatorName::Union => const { timing::point_literal(b"operators.kernel.union") },
            OperatorName::Words => const { timing::point_literal(b"operators.kernel.words") },
            OperatorName::Worklist => const { timing::point_literal(b"operators.kernel.worklist") },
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
            Function::Camel => const { timing::point_literal(b"operators.compare.bind.camel") },
            Function::Concat => const { timing::point_literal(b"operators.compare.bind.concat") },
            Function::EndsWith => {
                const { timing::point_literal(b"operators.compare.bind.ends_with") }
            }
            Function::FloatTextGreaterOrEqual => {
                const { timing::point_literal(b"operators.compare.bind.float_text_gte") }
            }
            Function::GlobAny => {
                const { timing::point_literal(b"operators.compare.bind.glob_any") }
            }
            Function::IntegerSuccessor => {
                const { timing::point_literal(b"operators.compare.bind.integer_successor") }
            }
            Function::Kebab => const { timing::point_literal(b"operators.compare.bind.kebab") },
            Function::Lower => const { timing::point_literal(b"operators.compare.bind.lower") },
            Function::Matches => const { timing::point_literal(b"operators.compare.bind.matches") },
            Function::NaturalLess => {
                const { timing::point_literal(b"operators.compare.bind.natural_lt") }
            }
            Function::NumericGreaterOrEqual => {
                const { timing::point_literal(b"operators.compare.bind.numeric_gte") }
            }
            Function::Pascal => const { timing::point_literal(b"operators.compare.bind.pascal") },
            Function::Snake => const { timing::point_literal(b"operators.compare.bind.snake") },
            Function::StartsWith => {
                const { timing::point_literal(b"operators.compare.bind.starts_with") }
            }
        }
    }
}

impl From<OperatorsPoint> for PointName {
    fn from(point: OperatorsPoint) -> Self {
        match point {
            OperatorsPoint::Prepare => const { timing::point_literal(b"operators.prepare") },
            OperatorsPoint::PrepareStep(name) => PrepareStepPoint::Step(name).into(),
            OperatorsPoint::Bind(function) => BindPoint::Function(function).into(),
            OperatorsPoint::Shape => const { timing::point_literal(b"operators.catalog.shape") },
            OperatorsPoint::Install => {
                const { timing::point_literal(b"ryo_operators::run::service::install") }
            }
            OperatorsPoint::WorkerFrame => {
                const { timing::point_literal(b"operators.worker.frame") }
            }
            OperatorsPoint::WorkerWords => {
                const { timing::point_literal(b"operators.worker.bind_words") }
            }
            OperatorsPoint::WorkerRestrict => {
                const { timing::point_literal(b"operators.worker.restrict") }
            }
            OperatorsPoint::WorkerRun => const { timing::point_literal(b"operators.worker.run") },
            OperatorsPoint::Run => const { timing::point_literal(b"operators.run") },
            OperatorsPoint::StopPolicy => const { timing::point_literal(b"operators.stop.policy") },
            OperatorsPoint::StopBinding => const { timing::point_literal(b"operators.stop.bind") },
            OperatorsPoint::Stop => const { timing::point_literal(b"operators.stop") },
            OperatorsPoint::Fill => const { timing::point_literal(b"operators.fill") },
            OperatorsPoint::Kernel(name) => KernelPoint::Operation(name).into(),
            OperatorsPoint::Probe => {
                const { timing::point_literal(b"operators.kernel.antijoin.probe") }
            }
            OperatorsPoint::Band => {
                const { timing::point_literal(b"operators.kernel.select.band") }
            }
            OperatorsPoint::Adjacency => {
                const { timing::point_literal(b"operators.kernel.closure.adjacency") }
            }
            OperatorsPoint::Render => const { timing::point_literal(b"operators.render") },
        }
    }
}

impl From<SlotReplacement> for OutcomeName {
    fn from(replacement: SlotReplacement) -> Self {
        match replacement {
            SlotReplacement::FirstWrite => const { timing::outcome_literal(b"FirstWrite") },
            SlotReplacement::Overwritten => const { timing::outcome_literal(b"Overwritten") },
        }
    }
}
