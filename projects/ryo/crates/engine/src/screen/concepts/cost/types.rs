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

impl From<WitnessFamily> for FamilyMask {
    fn from(family: WitnessFamily) -> Self {
        let shift: u8 = match family {
            WitnessFamily::Logic => 0_u8,
            WitnessFamily::Shape => 1_u8,
            WitnessFamily::Text => 2_u8,
            WitnessFamily::Fact => 3_u8,
            WitnessFamily::Parent => 4_u8,
            WitnessFamily::Child => 5_u8,
            WitnessFamily::Exclusion => 6_u8,
            WitnessFamily::Row => 7_u8,
            WitnessFamily::Schedule => 8_u8,
            WitnessFamily::Count => 9_u8,
            WitnessFamily::Sets => 10_u8,
            WitnessFamily::Filename => 11_u8,
            WitnessFamily::Project => 12_u8,
        };
        FamilyMask(1_u16 << shift)
    }
}
/// Fixed rank of each family in the build 139 scheduling order.
impl From<WitnessFamily> for Count {
    fn from(family: WitnessFamily) -> Self {
        let rank: usize = match family {
            WitnessFamily::Logic => 0_usize,
            WitnessFamily::Shape => 1_usize,
            WitnessFamily::Filename => 2_usize,
            WitnessFamily::Project => 3_usize,
            WitnessFamily::Text => 4_usize,
            WitnessFamily::Parent | WitnessFamily::Child => 5_usize,
            WitnessFamily::Row => 6_usize,
            WitnessFamily::Exclusion => 7_usize,
            WitnessFamily::Sets => 8_usize,
            WitnessFamily::Count => 9_usize,
            WitnessFamily::Fact => 10_usize,
            WitnessFamily::Schedule => 11_usize,
        };
        Count::from(rank)
    }
}
