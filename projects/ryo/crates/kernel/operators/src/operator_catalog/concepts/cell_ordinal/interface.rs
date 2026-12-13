//! Decode the low half of a physical cell.

/// Decode the low half of a physical cell.
pub(crate) trait CellOrdinal {
    /// Decode the low 32 bits as an identifier, ignoring any upper-half metadata.
    fn low_ordinal<T>(self) -> T
    where
        T: From<u32>;
}
