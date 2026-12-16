//! The structure of the domain data and operations on that structure.

use ryo_table::table::types::{CellKind, CellWord};

/// Independent streams keep schema inspection separate from lazy cell reads.
#[derive(Debug)]
pub struct ProjectedRow<K, V> {
    /// Logical kinds in destination order.
    pub kinds: K,
    /// Exactly one value per destination field.
    pub values: V,
}

impl<K: ExactSizeIterator<Item = CellKind>, V: ExactSizeIterator<Item = CellWord>>
    ProjectedRow<K, V>
{
    /// Append a single computed field, without materializing the prefix.
    pub(crate) fn with_field(
        self,
        field: CellKind,
        word: CellWord,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        self.with_fields(ProjectedRow {
            kinds: std::iter::once(field),
            values: std::iter::once(word),
        })
    }
    /// Concatenate the schema and cell streams in lockstep.
    pub(crate) fn with_fields(
        self,
        suffix: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        debug_assert_eq!(
            suffix.kinds.len(),
            suffix.values.len(),
            "one kind per projected field"
        );
        let width = self.values.len() + suffix.values.len();
        let mut kinds = self.kinds.chain(suffix.kinds);
        let mut values = self.values.chain(suffix.values);
        ProjectedRow {
            kinds: std::iter::repeat_n((), width)
                .map(move |()| kinds.next().unwrap_or(CellKind::Number)),
            values: std::iter::repeat_n((), width).map(move |()| values.next().unwrap_or_default()),
        }
    }
}
