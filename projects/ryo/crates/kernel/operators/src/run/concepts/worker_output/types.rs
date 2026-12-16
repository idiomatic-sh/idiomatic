//! Logical or physical output of a successful worker write.

/// A successful write always resolves the node, including when it emitted nothing.
#[derive(Debug)]
pub enum WrittenTable<T> {
    /// No physical writer was opened.
    Empty,
    /// The table belongs to the caller.
    Materialized(T),
}

impl<T> From<WrittenTable<T>> for Option<T> {
    fn from(output: WrittenTable<T>) -> Self {
        match output {
            WrittenTable::Empty => None,
            WrittenTable::Materialized(table) => Some(table),
        }
    }
}
