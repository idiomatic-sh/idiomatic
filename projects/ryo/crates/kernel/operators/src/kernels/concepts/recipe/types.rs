//! Operator-specific bindings retained after preparation.
use crate::operator_catalog::collections::operators::rank::types::RankLayers;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use regex::bytes::Regex;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;

/// Data a row operation needs after resolving its names once.
#[derive(Debug)]
pub(crate) enum BoundOperation {
    /// This operation uses its immutable arguments directly.
    Read,
    /// Compiled regex cloned into each worker before its first row visit.
    Pattern(Result<Regex, OperatorFault>),
    /// Bound scalar expressions and mapped projection.
    Select(Selection),
    /// First declared rank of each text across all layers.
    Ranks(Result<RankLayers, OperatorFault>),
    /// Input ordinals selected once at prepare time.
    Columns(Box<[ColumnNumber]>),
    /// Dictionary identities assigned once to the authored literals of each row.
    Rows(Box<[Box<[TextId]>]>),
}

/// Prepared kernel state shared by planning and the worker.
#[derive(Debug)]
pub(crate) struct StepRecipe {
    /// Operator identity associated with this binding or replacement.
    pub name: OperatorName,
    /// Operator-specific binding resolved during preparation.
    pub data: BoundOperation,
    /// Workers fork compiled matcher state once, on their first request.
    pub scope: RecipeScope,
}

/// Which owner retains this prepared step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecipeScope {
    /// The immutable prepared graph holds this recipe for every worker.
    Graph,
    /// Each worker retains its own prepared matcher or select state.
    Worker,
}
