//! The structure of the domain data and operations on that structure.

/// Independent streams keep schema inspection separate from lazy cell reads.
#[derive(Debug)]
pub struct ProjectedRow<K, V> {
    /// Logical kinds in destination order.
    pub kinds: K,
    /// Exactly one value per destination field.
    pub values: V,
}
