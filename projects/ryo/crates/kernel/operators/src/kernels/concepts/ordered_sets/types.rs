//! Availability of key ranges for a right-hand antijoin input.

/// The borrowed reader alone cannot supply key ranges for cross-file pruning.
#[derive(Debug)]
pub enum RightAccess<'a, Table> {
    /// Read the rows without range metadata.
    ReaderOnly,
    /// The backing table can supply key ranges for the projected columns.
    Table(&'a Table),
}
