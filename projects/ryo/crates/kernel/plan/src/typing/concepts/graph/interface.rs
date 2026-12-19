//! Typing for tree axis, edge traversal (`closure`/`follow`/`cycles`), `ordered-dfs`, and `worklist`.

use crate::typing::errors::TypingError;
use crate::typing::types::{OpName, TypedStep, TypingState};
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;

/// Infer column types for tree axes and graph traversals.
pub trait GraphServicePort {
    /// Type `axis`.
    ///
    /// # Errors
    /// Returns a refusal when the axis arguments cannot identify compatible node columns.
    fn type_axis(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `closure`, `follow`, and `cycles`.
    ///
    /// # Errors
    /// Returns a refusal when the traversal keys do not satisfy the edge schema.
    fn type_edge_walk(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `ordered-dfs`.
    ///
    /// # Errors
    /// Returns a refusal when the graph keys or traversal order are invalid.
    fn type_ordered_dfs(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `worklist`.
    ///
    /// # Errors
    /// Returns a refusal when the graph, state and lattice columns are incompatible.
    fn type_worklist(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;
}
