//! Indexed and textual access to a published syntax file.
use super::interface::TreeLookupServicePort;
use crate::numbering::interface::NumberingServicePort;
use crate::tree_read::constants::POSTING_POOL_LIMIT;
use crate::tree_read::schema::AttachedChild;
use crate::tree_read::types::{
    Element, ElementForm, FileColumns, FileTreePoint, KindBits, KindsPresent, Presence, PropertyId,
    PropertyText, TokenText,
};
use crate::tree_text::interface::TreeTextServicePort;
use instrumentation::Instruments;
use ryo_table::row_lookup::interface::{FilePostingsServicePort as _, RowLookupServicePort};
use ryo_table::row_lookup::types::{ColumnIndex, IndexKey, IndexSpare};
use ryo_table::table::types::{NameText, Offset, Position};
use std::sync::{Arc, Mutex, PoisonError};
/// Measurement and query dependencies selected for a worker.
#[derive(Clone)]
pub(super) struct TreeLookupService<I, L, N, T> {
    /// Charge cold offset builds to this worker.
    instruments: I,
    /// Ordered postings.
    indexes: L,
    /// Grammar membership.
    numbering: N,
    /// Property text reader.
    text: T,
    /// Shared pool of reusable posting buffers across lookup clones.
    postings: Arc<Mutex<Vec<IndexSpare>>>,
}
/// One lazy lookup boundary.
#[derive(Clone, Copy)]
enum Boundary {
    /// First byte.
    Start,
    /// Exclusive upper bound.
    End,
}

impl<I, L, N, T> TreeLookupService<I, L, N, T>
where
    I: Instruments,
{
    /// Bind each query capability once for the worker.
    pub(super) fn new(instruments: I, indexes: L, numbering: N, text: T) -> Self {
        Self {
            instruments,
            indexes,
            numbering,
            text,
            postings: Arc::new(Mutex::new(Vec::new())),
        }
    }
    /// Build a previously unrequested offset index, reusing spare capacity from the shared pool.
    fn build_offset_index(&self, columns: &FileColumns, side: Boundary) -> ColumnIndex
    where
        L: RowLookupServicePort,
    {
        let topology = &columns.topology;
        let mut spare = self
            .postings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop()
            .unwrap_or_else(IndexSpare::empty);
        let index =
            L::File::from((&self.indexes, &mut spare)).build(topology.span.iter().map(|span| {
                IndexKey::from(u64::from(u32::from(match side {
                    Boundary::Start => span.start,
                    Boundary::End => span.end,
                })))
            }));
        let mut pool = self.postings.lock().unwrap_or_else(PoisonError::into_inner);
        if pool.len() < POSTING_POOL_LIMIT {
            pool.push(spare);
        }
        index
    }

    /// Borrow matching element positions from an initialized offset index.
    fn positions_at<'a>(
        &self,
        index: &'a ColumnIndex,
        at: Offset,
    ) -> impl Iterator<Item = Position> + 'a
    where
        L: RowLookupServicePort,
    {
        self.indexes
            .get(index, IndexKey::from(u64::from(u32::from(at))))
            .0
            .iter()
            .map(|row| Position::from(u32::from(*row)))
    }
}
impl<I, L, N, T> TreeLookupServicePort for TreeLookupService<I, L, N, T>
where
    I: Instruments,
    L: RowLookupServicePort + 'static,
    N: NumberingServicePort,
    T: TreeTextServicePort,
{
    fn recycle(&mut self, index: ColumnIndex) {
        let mut spare = self
            .postings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop()
            .unwrap_or_else(IndexSpare::empty);
        let retained = L::File::from((&self.indexes, &mut spare)).give_back(index);
        let mut pool = self.postings.lock().unwrap_or_else(PoisonError::into_inner);
        if usize::from(retained) > 0 && pool.len() < POSTING_POOL_LIMIT {
            pool.push(spare);
        }
    }
    fn release_postings(&mut self) {
        self.postings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
    fn kinds<'a>(&self, columns: &'a FileColumns) -> impl Iterator<Item = KindBits> + 'a {
        self.numbering.kinds(&columns.present)
    }
    fn presence_of(&self, columns: &FileColumns, kind: KindBits) -> Presence {
        self.numbering.presence_of(&columns.present, kind)
    }
    fn intersects(&self, columns: &FileColumns, clause: &KindsPresent) -> Presence {
        self.numbering.intersects(&columns.present, clause)
    }
    fn form_of(&self, columns: &FileColumns, at: Position) -> ElementForm {
        let segment = columns.segments.partition_point(|seg| seg.end <= at);
        if let Some(seg) = columns.segments.get(segment)
            && at >= seg.root
        {
            if at >= seg.tokens {
                ElementForm::Token
            } else {
                ElementForm::Node
            }
        } else if usize::try_from(u32::from(at)).unwrap_or(usize::MAX)
            >= usize::from(columns.topology.nodes)
            && usize::try_from(u32::from(at)).unwrap_or(usize::MAX) < columns.kind.len()
        {
            ElementForm::Token
        } else {
            ElementForm::Node
        }
    }
    fn child_rows<'a>(
        &self,
        columns: &'a FileColumns,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let attached = columns.topology.attached.get_or_init(|| {
            let mut roots: Vec<_> = columns
                .segments
                .iter()
                .map(|segment| AttachedChild {
                    host: segment.host,
                    root: segment.root,
                })
                .collect();
            roots.sort_unstable();
            roots
        });
        let first = attached.partition_point(|child| child.host < at);
        let trailing = match attached.get(first..) {
            Some(slice) => slice,
            None => &[],
        };
        Element::from((columns, at))
            .children
            .iter()
            .copied()
            .chain(
                trailing
                    .iter()
                    .take_while(move |child| child.host == at)
                    .map(|child| child.root),
            )
            .filter(move |child| *child != at && Element::from((columns, *child)).parent == at)
    }
    fn starting_at<'a>(
        &self,
        columns: &'a FileColumns,
        at: Offset,
    ) -> impl Iterator<Item = Position> + 'a {
        let index = columns.topology.by_start.get_or_init(|| {
            self.instruments
                .measure(FileTreePoint::OffsetIndex.into(), || {
                    self.build_offset_index(columns, Boundary::Start)
                })
        });
        self.positions_at(index, at)
    }
    fn ending_at<'a>(
        &self,
        columns: &'a FileColumns,
        at: Offset,
    ) -> impl Iterator<Item = Position> + 'a {
        let index = columns.topology.by_end.get_or_init(|| {
            self.instruments
                .measure(FileTreePoint::OffsetIndex.into(), || {
                    self.build_offset_index(columns, Boundary::End)
                })
        });
        self.positions_at(index, at)
    }
    fn decoded_of<'a>(&self, columns: &'a FileColumns, at: Position) -> TokenText<'a> {
        let records = &columns.decoded.ready;
        let Ok(index) = records.binary_search_by_key(&at, |entry| entry.key) else {
            return TokenText::AsWritten;
        };
        records
            .get(index)
            .and_then(|entry| columns.texts.get(entry.text.clone()))
            .map_or(TokenText::AsWritten, |text| {
                TokenText::Decoded(NameText::from(text))
            })
    }
    fn property_of<'a>(
        &self,
        columns: &'a FileColumns,
        at: Position,
        property: PropertyId,
    ) -> PropertyText<'a> {
        self.text.property_of(columns, at, property)
    }
}
