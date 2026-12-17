//! Typing for tree axis, edge traversal (`closure`/`follow`/`cycles`), `ordered-dfs`, and `worklist`.

use crate::typing::errors::TypingError;
use crate::typing::types::{OpName, TypedStep, TypingState};
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;

/// Infer column types for tree axes and graph traversals.
pub trait GraphServicePort {
    /// Type `axis`.
    fn type_axis(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `closure`, `follow`, and `cycles`.
    fn type_edge_walk(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `ordered-dfs`.
    fn type_ordered_dfs(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `worklist`.
    fn type_worklist(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;
}
