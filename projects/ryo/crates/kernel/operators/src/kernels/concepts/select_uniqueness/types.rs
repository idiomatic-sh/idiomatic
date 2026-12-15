//! Evidence available to a duplicate elimination policy.

/// Whether the compiler can prove that a projection retains unique rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyUniqueness {
    /// Output rows are guaranteed unique without deduplication.
    Unique,
    /// Duplicate tuples cannot be ruled out.
    NonUnique,
}

/// Structural evidence from a bound projection, independent of private expression trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectionFacts {
    /// Computed, full-width or multiplicity-sensitive output must retain its row stream.
    Preserve,
    /// A single input loses columns during projection.
    SingleSource(KeyUniqueness),
    /// A per-file join loses columns and downstream consumers ignore multiplicity.
    Join {
        /// Whether the join retains its discriminating columns.
        witness: KeyUniqueness,
        /// Whether the projected columns preserve a unique key across the pair.
        pair: KeyUniqueness,
    },
}

/// How to deliver rows after projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowDelivery {
    /// Preserve matching rows in encounter order.
    All,
    /// Emit the first occurrence of each projected tuple.
    Distinct,
}
