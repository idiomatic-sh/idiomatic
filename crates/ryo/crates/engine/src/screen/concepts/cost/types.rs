//! Witness test families and fixed pricing primitives.

use ryo_table::Count;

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

impl TestPrice {
    /// Constructs a price for a single family with its assigned cost.
    #[must_use = "Use the constructed TestPrice to compare and order witness branches."]
    pub(crate) const fn of_family(family: WitnessFamily, cost: Count) -> Self {
        Self {
            mask: family_bit(family),
            cost,
        }
    }

    /// Combines two branch prices by unioning masks and taking the maximum cost.
    #[must_use = "Use the combined TestPrice to propagate parent expression cost."]
    pub(crate) fn combined(self, other: Self) -> Self {
        let left_cost = usize::from(self.cost);
        let right_cost = usize::from(other.cost);
        Self {
            mask: FamilyMask(self.mask.0 | other.mask.0),
            cost: Count::from(left_cost.max(right_cost)),
        }
    }
}

/// Returns the one-bit mask representing `family`.
#[must_use = "Use the bitmask to record reached witness families."]
pub(crate) const fn family_bit(family: WitnessFamily) -> FamilyMask {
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

/// Default fixed cost per witness family, matching build 139's cost order.
#[must_use = "Pass the default family cost to WitnessProgram::arrange_by."]
pub(crate) fn default_family_cost(family: WitnessFamily) -> Count {
    let rank: usize = match family {
        WitnessFamily::Logic => 0_usize,
        WitnessFamily::Shape => 1_usize,
        WitnessFamily::Filename => 2_usize,
        WitnessFamily::Project => 3_usize,
        WitnessFamily::Text => 4_usize,
        WitnessFamily::Parent | WitnessFamily::Child => 5_usize,
        WitnessFamily::Exclusion => 6_usize,
        WitnessFamily::Sets => 7_usize,
        WitnessFamily::Count => 8_usize,
        WitnessFamily::Fact => 9_usize,
        WitnessFamily::Row => 10_usize,
        WitnessFamily::Schedule => 11_usize,
    };
    Count::from(rank)
}
