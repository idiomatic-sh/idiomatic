//! Error contract for Stage-1 and Stage-2 plan admissibility validation.

use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::{SyntaxProperty, WordText};
use thiserror::Error;

/// Failure when validating or admitting a Stage-1 or Stage-2 query plan.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ComparePlanError {
    /// Structural lowering error in a Stage-1 `match` or `extract` clause.
    #[error("structural pattern fault")]
    Pattern(PatternFault),
    /// An expression, operator, or emit anchor violated Stage-2 cell typing or binding rules.
    #[error("invalid Stage-2 expression or comparison")]
    InvalidExpression,
    /// A regex or glob literal failed syntax validation or compilation.
    #[error("invalid regex or glob pattern: {}", .0.as_ref())]
    InvalidRegex(WordText),
    /// Multi-relation `compare` join or correlated subquery lacked a non-constant equi-join key.
    #[error("unbounded non-equi or constant-key Cartesian join is forbidden")]
    UnboundedJoin,
    /// A Stage-1 match or extract clause demands a `SyntaxProperty` unsupported by the provider.
    #[error("syntax property `{0:?}` is not supported by this provider")]
    UnsupportedProperty(SyntaxProperty),
    /// A Stage-1 wildcard or flat `line`/`token _` clause lacks any indexable physical discriminator.
    #[error("unkinded flat or wildcard clause lacks any indexable physical discriminator")]
    UnindexableClause,
}

impl From<PatternFault> for ComparePlanError {
    fn from(fault: PatternFault) -> Self {
        Self::Pattern(fault)
    }
}
