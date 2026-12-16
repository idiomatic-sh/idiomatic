//! A full row keeps every cursor in source order with no copies of the cells.

/// Only column access can construct a complete row. Arbitrary key subsets cannot be projected as one.
pub(crate) struct WholeColumns<C>(pub(super) Vec<C>);

impl<C> AsRef<[C]> for WholeColumns<C> {
    fn as_ref(&self) -> &[C] {
        &self.0
    }
}

impl<C> From<WholeColumns<C>> for Vec<C> {
    fn from(columns: WholeColumns<C>) -> Self {
        columns.0
    }
}
