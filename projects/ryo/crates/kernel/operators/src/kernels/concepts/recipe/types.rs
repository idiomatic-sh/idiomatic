//! Operator-specific bindings retained after preparation.

use crate::operator_catalog::collections::operators::{
    rank::types::RankLayers, select::types::Selection,
};
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::TextId;
use ryo_table::ColumnNumber;

/// Data a row operation needs after resolving its names once.
#[derive(Debug)]
pub(crate) enum BoundOperation {
    /// This operation uses its immutable arguments directly.
    Read,
    /// Compiled regex cloned into each worker before its first row visit.
    Pattern(Result<regex::bytes::Regex, OperatorFault>),
    /// Bound scalar expressions and mapped projection.
    Select(Selection),
    /// First declared rank of each text across all layers.
    Ranks(Result<RankLayers, OperatorFault>),
    /// Input ordinals selected once at prepare time.
    Columns(Box<[ColumnNumber]>),
    /// Dictionary identities assigned once to the authored literals of each row.
    Rows(Box<[Box<[TextId]>]>),
}

/// Immutable operator-specific record shared through the prepared graph.
///
/// The recipe's constructor belongs to the kernel that prepared it.
///
/// ```compile_fail,E0423
/// use ryo_operators::PreparedStep;
/// fn forged() -> PreparedStep { PreparedStep(todo!()) }
/// ```
///
/// Borrowing a recipe for a read cannot replace the owner's value.
///
/// ```compile_fail,E0594
/// use ryo_operators::PreparedStep;
/// fn overwrite(view: &PreparedStep, other: PreparedStep) { *view = other; }
/// ```
#[derive(Debug)]
pub struct PreparedStep(StepRecipe);

/// Prepared kernel state shared by planning and the worker.
#[derive(Debug)]
pub(crate) struct StepRecipe {
    /// Operator identity associated with this binding or replacement.
    pub name: OperatorName,
    /// Operator-specific binding resolved during preparation.
    pub data: BoundOperation,
    /// Workers fork compiled matcher state once, on their first request.
    pub scope: RecipeScope,
    /// Precompiled static `Select` execution plan built inline when the `StepRecipe` is bound.
    pub select_plan: crate::kernels::concepts::select_plan::schema::CompiledSelectPlan,
}

impl AsRef<StepRecipe> for PreparedStep {
    fn as_ref(&self) -> &StepRecipe {
        &self.0
    }
}

impl AsMut<StepRecipe> for PreparedStep {
    fn as_mut(&mut self) -> &mut StepRecipe {
        &mut self.0
    }
}

impl From<StepRecipe> for PreparedStep {
    fn from(value: StepRecipe) -> Self {
        Self(value)
    }
}

/// Which owner retains this prepared step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecipeScope {
    /// The immutable prepared graph holds this recipe for every worker.
    Graph,
    /// Each worker retains its own prepared matcher or select state.
    Worker,
}
