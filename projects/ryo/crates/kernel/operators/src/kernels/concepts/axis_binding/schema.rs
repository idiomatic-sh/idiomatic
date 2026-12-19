//! An axis may use native hierarchy data or a materialized table.
/// The backing rows available to one traversal.
#[derive(Debug)]
pub enum AxisRows<R> {
    /// No materialized input was requested.
    Native,
    /// Use the selected materialized reader.
    Materialized(R),
}

impl<R> From<Option<R>> for AxisRows<R> {
    fn from(rows: Option<R>) -> Self {
        match rows {
            Some(reader) => Self::Materialized(reader),
            None => Self::Native,
        }
    }
}
impl<R> From<AxisRows<R>> for Option<R> {
    fn from(rows: AxisRows<R>) -> Self {
        match rows {
            AxisRows::Materialized(reader) => Some(reader),
            AxisRows::Native => None,
        }
    }
}
