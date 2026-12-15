//! Types identifying incomplete inputs and their uncertainty scope.
use instrumentation::PointName;
use ryo_operators::PlanNodeId;
use ryo_relations::cells::types::FileId;

/// One plan input node whose rows were read only in part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IncompleteRead {
    /// Plan node carrying the incomplete input.
    pub input: PlanNodeId,
    /// Scope of rows that may be missing from this input.
    pub scope: IncompleteScope,
}

/// Scope of uncertainty attached to an [`IncompleteRead`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IncompleteScope {
    /// Missing rows may affect any file across the repository.
    Repository,
    /// Missing rows are confined to one specific file.
    File(FileId),
}

/// Selected execution graph and absence rules for one evaluation worker.
#[derive(Debug)]
pub struct CompletenessParts<R, P, Op> {
    /// Bound operator graph used across normal and restricted steps.
    pub runner: R,
    /// Operator vocabulary for lookup in the worker and its readiness checks.
    pub operators: Op,
    /// Selected rule for incomplete negative, grouping and ordering inputs.
    pub classifier: P,
}

/// Caller-selected recorder for classifying incomplete reads.
#[derive(Clone, Debug)]
pub struct CompletenessInputs<I> {
    /// Recorder shared with the evaluation worker.
    pub instruments: I,
}

/// Measurements belonging to the shared classifier.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CompletenessPoint {
    /// Determine how a step depends on incomplete inputs.
    Sensitivity,
}

impl From<CompletenessPoint> for PointName {
    fn from(point: CompletenessPoint) -> Self {
        match point {
            CompletenessPoint::Sensitivity => {
                const { instrumentation::point_literal(super::constants::POINT_SENSITIVITY) }
            }
        }
    }
}
