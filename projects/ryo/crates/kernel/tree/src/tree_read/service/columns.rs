//! Column projections, constants, and indexing implementations for `FileColumns`.

use super::{children_of_columns, position, slot, span_of_columns};
use crate::tree_read::types::{
    ChildOrdinal, Element, FieldCode, FileColumns, FileSummary, Flags, KindBits,
};
use ryo_table::table::types::{Count, Position};
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::ops::Index;

impl FieldCode {
    /// A field absent from the grammar.
    pub const NO_FIELD: Self = Self(0);
}
impl Flags {
    /// A written token.
    pub const TOKEN: Self = Self(1);
    /// An implied node.
    pub const IMPLIED: Self = Self(2);
}
impl KindBits {
    /// Zero grammar kind code.
    pub const ZERO: Self = Self(0);
    /// Initial parser vocabulary budget.
    pub const KIND_LIMIT: Count = Count(1024);
}
impl Debug for FileColumns {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&self.kind.len())
            .finish()
    }
}

impl<'a> From<(&'a FileColumns, Position)> for Element<'a> {
    #[inline]
    fn from((columns, at): (&'a FileColumns, Position)) -> Self {
        Self {
            kind: columns
                .kind
                .get(slot(at))
                .copied()
                .unwrap_or(KindBits::ZERO),
            parent: columns.topology.parent.get(slot(at)).copied().unwrap_or(at),
            span: span_of_columns(columns, at),
            field: columns
                .field
                .get(slot(at))
                .copied()
                .unwrap_or(FieldCode::NO_FIELD),
            ordinal: columns
                .ordinal
                .get(slot(at))
                .copied()
                .unwrap_or_else(|| ChildOrdinal::from(0)),
            subtree_end: columns
                .topology
                .subtree_end
                .get(slot(at))
                .copied()
                .unwrap_or_else(|| Position::from(u32::from(at).saturating_add(1))),
            children: children_of_columns(columns, at),
        }
    }
}

impl<'a> From<&'a FileColumns> for FileSummary<'a> {
    #[inline]
    fn from(columns: &'a FileColumns) -> Self {
        Self {
            kinds: &columns.kind,
            elements: Count::from(columns.kind.len()),
            nodes: columns.topology.nodes,
            own_end: columns
                .segments
                .first()
                .map_or_else(|| position(columns.kind.len()), |segment| segment.root),
            acceptance: columns.acceptance,
            errors: Count::from(columns.diagnostics.len()),
        }
    }
}

impl Index<KindBits> for FileColumns {
    type Output = [Position];
    fn index(&self, index: KindBits) -> &Self::Output {
        let by_kind = &self.topology.by_kind;
        let code = usize::from(u16::from(index));
        let Some(&[start, end]) = by_kind.offsets.get(code..code + 2_usize) else {
            return &[];
        };
        let from = usize::try_from(start).unwrap_or(usize::MAX);
        let to = usize::try_from(end).unwrap_or(usize::MAX);
        by_kind.positions.get(from..to).unwrap_or_default()
    }
}

impl Index<FieldCode> for FileColumns {
    type Output = [Position];
    fn index(&self, index: FieldCode) -> &Self::Output {
        self.topology
            .by_field
            .get(usize::from(u16::from(index)))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}
