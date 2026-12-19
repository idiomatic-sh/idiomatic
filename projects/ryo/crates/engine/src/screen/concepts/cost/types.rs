//! Witness test families and fixed pricing data types.
use ryo_table::table::types::Count;

/// Witness test family used to order cheaper checks ahead of expensive checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WitnessFamily {
    /// Boolean combinators and constants.
    Logic,
    /// Node kind, field, and parent-presence checks.
    Shape,
    /// Syntax text and span pattern checks.
    Text,
    /// Filled relation checks.
    Fact,
    /// Parent and ancestor tree walks.
    Parent,
    /// Child and descendant tree walks.
    Child,
    /// Antijoin and proven difference exclusions.
    Exclusion,
    /// Same-row correlated relation checks.
    Row,
    /// Scheduled or expensive relation checks.
    Schedule,
    /// Distinct descendant count checks.
    Count,
    /// Source-byte and set membership checks.
    Sets,
    /// File path glob and pattern checks.
    Filename,
    /// Project-scoped relation checks.
    Project,
}

/// Bitmask tracking which witness families a sub-expression reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct FamilyMask(pub u16);

/// Cost summary for one compiled witness node or file need.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TestPrice {
    /// Families reached by this sub-expression.
    pub mask: FamilyMask,
    /// Highest family price across this sub-expression.
    pub cost: Count,
}

/// Crate-internal wrapper for classifying private screen instructions into a [`WitnessFamily`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ClassifiedFamily(pub(super) WitnessFamily);
