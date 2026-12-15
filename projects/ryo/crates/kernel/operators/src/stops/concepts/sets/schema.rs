//! Native column mappings for projected and complete views.
use ryo_table::table::schema::ColumnNumber;

/// The projection and its requested logical column.
pub(crate) struct Projection<'a>(pub &'a [ColumnNumber], pub ColumnNumber);
/// Restore the physical native column underlying a projected or complete view.
impl From<Projection<'_>> for Option<ColumnNumber> {
    fn from(Projection(columns, column): Projection<'_>) -> Self {
        if columns.is_empty() {
            return Some(column);
        }
        let Ok(index) = usize::try_from(u32::from(column)) else {
            return None;
        };
        columns.get(index).copied()
    }
}
