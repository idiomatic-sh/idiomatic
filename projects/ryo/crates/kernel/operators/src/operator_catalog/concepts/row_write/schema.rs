//! The structure of the domain data and operations on that structure.

use ryo_table::table::types::{CellKind, CellWord};
use std::iter::Chain;

/// Independent streams keep schema inspection separate from lazy cell reads.
#[derive(Debug)]
pub struct ProjectedRow<K, V> {
    /// Logical kinds in destination order.
    pub kinds: K,
    /// Exactly one value per destination field.
    pub values: V,
}

/// A chain whose total field count was checked to fit in usize before construction.
pub(crate) struct JoinedFields<A, B>(Chain<A, B>);
impl<A: ExactSizeIterator, B: ExactSizeIterator<Item = A::Item>> Iterator for JoinedFields<A, B> {
    type Item = A::Item;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}
impl<A: ExactSizeIterator, B: ExactSizeIterator<Item = A::Item>> ExactSizeIterator
    for JoinedFields<A, B>
{
}

/// Crate-internal wrapper keeping private iterator `From` impls off public [`ProjectedRow`].
pub(crate) struct InternalRow<K, V>(pub(crate) ProjectedRow<K, V>);

impl<K, V, S, T> From<(ProjectedRow<K, V>, ProjectedRow<S, T>)>
    for InternalRow<JoinedFields<K, S>, JoinedFields<V, T>>
where
    K: ExactSizeIterator<Item = CellKind>,
    S: ExactSizeIterator<Item = CellKind>,
    V: ExactSizeIterator<Item = CellWord>,
    T: ExactSizeIterator<Item = CellWord>,
{
    fn from((prefix, suffix): (ProjectedRow<K, V>, ProjectedRow<S, T>)) -> Self {
        assert_eq!(
            prefix.kinds.len(),
            prefix.values.len(),
            "one kind per prefix field"
        );
        assert_eq!(
            suffix.kinds.len(),
            suffix.values.len(),
            "one kind per suffix field"
        );
        assert!(
            prefix.kinds.len().checked_add(suffix.kinds.len()).is_some(),
            "projected width must fit in usize"
        );
        Self(ProjectedRow {
            kinds: JoinedFields(prefix.kinds.chain(suffix.kinds)),
            values: JoinedFields(prefix.values.chain(suffix.values)),
        })
    }
}
