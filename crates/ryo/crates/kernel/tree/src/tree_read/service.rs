//! Traverse finished columns and lazily build offset indexes.

use super::schema::EncodedKind;
use super::schema::EncodedOrdinal;
use super::schema::EncodedProperty;
use super::schema::{AttachedChild, Topology};
use super::schema::{EncodedCode, EncodedField};
/// Native address of an item within a contiguous storage column.
type StorageIndex = usize;
use super::types::{
    AttachedRoot, ChildOrdinal, DiagnosticCode, ElementForm, FieldCode, FileColumns, FileTree,
    FileTreeStorage, Implied, KindBits, KindsPresent, MaskWord, Presence, PropertyId,
    wrap_child_ordinal, wrap_diagnostic_code, wrap_field_code, wrap_kind_bits, wrap_property_id,
};
use instrumentation::Instruments;
use ryo_table::{ColumnIndex, IndexBuilder, IndexKey, IndexSpare};
use std::sync::OnceLock;

/// Compose file-local storage with the worker’s index builder.
#[must_use = "the tree retains its worker’s reusable index storage"]
///
/// ```
/// let builder = ryo_table::IndexBuilder::new(instrumentation::Off);
/// let tree = ryo_tree::tree_read::service::with_indexes(builder);
/// assert_eq!(usize::from(ryo_tree::TreeRead::element_count(&tree)), 0);
/// ```
pub fn with_indexes<I>(indexes: IndexBuilder<I>) -> FileTree<I> {
    FileTree::from(FileTreeStorage {
        columns: FileColumns::default(),
        indexes,
    })
}

/// Produce the default collaborator selected by a concrete `Default` impl.
fn default_value<T>() -> T
where
    T: Default,
{
    T::default()
}

impl Default for FileTree {
    fn default() -> Self {
        with_indexes(IndexBuilder::new(default_value()))
    }
}

/// Convert a stored element position to its column index.
pub(crate) fn slot(id: Position) -> StorageIndex {
    usize::try_from(u32::from(id)).unwrap_or(usize::MAX)
}

/// Saturating grammar position assigned to an element slot.
pub(crate) fn position(index: StorageIndex) -> Position {
    Position::from(u32::try_from(index).unwrap_or(u32::MAX))
}

/// Lazily build and then borrow one selected file-offset index.
pub(super) fn offsets<'t>(
    topology: &'t Topology,
    cache: &'t OnceLock<ColumnIndex>,
    at: Offset,
    build: impl FnOnce(&mut IndexSpare) -> ColumnIndex,
) -> impl Iterator<Item = Position> + 't {
    let index = cache.get_or_init(|| {
        let mut spare = topology
            .spare
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        build(&mut spare)
    });
    ryo_table::row_lookup::service::get(index, IndexKey::from(u64::from(u32::from(at))))
        .0
        .iter()
        .map(|row| Position::from(u32::from(*row)))
}

/// Borrow the source-order children of one element directly from tree columns.
pub(crate) fn children_of_columns(columns: &FileColumns, at: Position) -> &[Position] {
    columns
        .topology
        .child_range
        .get(slot(at))
        .and_then(|range| {
            columns
                .topology
                .children
                .get(slot(range.start)..slot(range.end))
        })
        .unwrap_or_default()
}

/// Borrow the original source byte span of one element directly from tree columns.
pub(crate) fn span_of_columns(columns: &FileColumns, at: Position) -> ByteSpan {
    columns
        .topology
        .span
        .get(slot(at))
        .copied()
        .unwrap_or(ByteSpan {
            start: Offset::from(0),
            end: Offset::from(0),
        })
}

/// Decode a little-endian zero-based position of an element among its parent’s children.
#[must_use = "use the decoded value to address its tree entry"]
pub const fn child_ordinal_from_le_bytes(value: EncodedOrdinal) -> ChildOrdinal {
    wrap_child_ordinal(u32::from_le_bytes(value))
}

/// Decode a little-endian grammar code naming the field an element fills.
#[must_use = "use the decoded value to address its tree entry"]
pub const fn field_code_from_le_bytes(value: EncodedField) -> FieldCode {
    wrap_field_code(u16::from_le_bytes(value))
}

/// Decode a little-endian numeric grammar kind of a node or token.
#[must_use = "use the decoded value to address its tree entry"]
pub const fn kind_bits_from_le_bytes(value: EncodedKind) -> KindBits {
    wrap_kind_bits(u16::from_le_bytes(value))
}

/// Decode a little-endian parser vocabulary code for a scalar node property.
#[must_use = "use the decoded value to address its tree entry"]
pub const fn property_id_from_le_bytes(value: EncodedProperty) -> PropertyId {
    wrap_property_id(u16::from_le_bytes(value))
}

use super::constants::{EMPTY_CODE, NO_FIELD};
use super::interface::TreeRead;
use ryo_table::{ByteSpan, Count, Offset, Position};

/// Decode a parser report's static UTF-8 identifier.
///
/// # Panics
///
/// Invalid UTF-8 cannot identify a diagnostic.
#[must_use = "the code identifies a parser diagnostic"]
pub const fn diagnostic_code_literal<const N: usize>(
    bytes: &'static EncodedCode<N>,
) -> DiagnosticCode {
    let decoded = str::from_utf8(bytes);
    assert!(decoded.is_ok(), "diagnostic codes must be UTF-8");
    let code = match decoded {
        Ok(text) => text,
        Err(_) => EMPTY_CODE,
    };
    wrap_diagnostic_code(code)
}

/// Read the compact kind-code column in position order.
#[must_use = "the borrowed kind codes describe the tree's elements"]
///
/// ```
/// use ryo_tree::{FileTree, TreeWrite as _, tree_write::service::{finished,writer}};
/// let mut tree=FileTree::default(); let mut sink=writer(&mut tree,4.into());
/// sink.enter_node(3.into(),0.into(),0.into()); sink.leave_node(0.into());
/// assert_eq!(ryo_tree::tree_read::service::kind_codes(finished(&mut sink)), &[3.into()]);
/// ```
pub fn kind_codes<I>(tree: &FileTree<I>) -> &[KindBits] {
    &tree.as_ref().columns.kind
}

/// The parser records inferred positions in ascending order.
pub(crate) fn implied(positions: &super::schema::ImpliedPositions, at: Position) -> Implied {
    if positions.latest.is_some_and(|latest| {
        at == latest || (at < latest && positions.previous.binary_search(&at).is_ok())
    }) {
        Implied::Yes
    } else {
        Implied::No
    }
}

impl<I: Instruments> TreeRead for FileTree<I> {
    fn kind_of(&self, at: Position) -> KindBits {
        self.as_ref()
            .columns
            .kind
            .get(slot(at))
            .copied()
            .unwrap_or_default()
    }
    fn parent_of(&self, at: Position) -> Position {
        self.as_ref()
            .columns
            .topology
            .parent
            .get(slot(at))
            .copied()
            .unwrap_or(at)
    }
    fn span_of(&self, at: Position) -> ByteSpan {
        span_of_columns(&self.as_ref().columns, at)
    }
    fn field_of(&self, at: Position) -> FieldCode {
        self.as_ref()
            .columns
            .field
            .get(slot(at))
            .copied()
            .unwrap_or(NO_FIELD)
    }
    fn ordinal_of(&self, at: Position) -> ChildOrdinal {
        self.as_ref()
            .columns
            .ordinal
            .get(slot(at))
            .copied()
            .unwrap_or_else(|| ChildOrdinal::from(0))
    }
    fn implied_of(&self, at: Position) -> Implied {
        implied(&self.as_ref().columns.topology.implied, at)
    }
    fn form_of(&self, at: Position) -> ElementForm {
        let columns = &self.as_ref().columns;
        let segment = columns.segments.partition_point(|seg| seg.end <= at);
        if let Some(seg) = columns.segments.get(segment)
            && at >= seg.root
        {
            if at >= seg.tokens {
                ElementForm::Token
            } else {
                ElementForm::Node
            }
        } else if slot(at) >= usize::from(columns.topology.nodes) && slot(at) < columns.kind.len() {
            ElementForm::Token
        } else {
            ElementForm::Node
        }
    }
    fn subtree_end_of(&self, at: Position) -> Position {
        self.as_ref()
            .columns
            .topology
            .subtree_end
            .get(slot(at))
            .copied()
            .unwrap_or_else(|| Position::from(u32::from(at).saturating_add(1)))
    }
    fn children_of(&self, at: Position) -> &[Position] {
        children_of_columns(&self.as_ref().columns, at)
    }
    fn child_rows(&self, at: Position) -> impl Iterator<Item = Position> + '_ {
        let columns = &self.as_ref().columns;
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
        self.children_of(at)
            .iter()
            .copied()
            .chain(
                attached
                    .get(first..)
                    .unwrap_or_default()
                    .iter()
                    .take_while(move |child| child.host == at)
                    .map(|child| child.root),
            )
            .filter(move |child| *child != at && self.parent_of(*child) == at)
    }
    fn attached_roots(&self) -> &[AttachedRoot] {
        let columns = &self.as_ref().columns;
        columns.roots.get_or_init(|| {
            columns
                .topology
                .parent
                .iter()
                .copied()
                .enumerate()
                .skip(1)
                .filter(|(idx, parent)| *idx == slot(*parent))
                .map(|(_, root)| AttachedRoot {
                    field: self.field_of(root),
                    root,
                })
                .collect()
        })
    }
    fn ids_of_kind(&self, kind: KindBits) -> &[Position] {
        self.as_ref()
            .columns
            .topology
            .by_kind
            .get(usize::from(u16::from(kind)))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    fn ids_of_field(&self, field: FieldCode) -> &[Position] {
        self.as_ref()
            .columns
            .topology
            .by_field
            .get(usize::from(u16::from(field)))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    fn starting_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        let storage = self.as_ref();
        let topology = &storage.columns.topology;
        offsets(topology, &topology.by_start, at, |spare| {
            storage.indexes.build(
                topology
                    .span
                    .iter()
                    .map(|span| IndexKey::from(u64::from(u32::from(span.start)))),
                spare,
            )
        })
    }
    fn ending_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        let storage = self.as_ref();
        let topology = &storage.columns.topology;
        offsets(topology, &topology.by_end, at, |spare| {
            storage.indexes.build(
                topology
                    .span
                    .iter()
                    .map(|span| IndexKey::from(u64::from(u32::from(span.end)))),
                spare,
            )
        })
    }
    fn kinds_present(&self) -> &KindsPresent {
        &self.as_ref().columns.present
    }
    fn node_count(&self) -> Count {
        self.as_ref().columns.topology.nodes
    }
    fn element_count(&self) -> Count {
        Count::from(self.as_ref().columns.kind.len())
    }
    fn own_end(&self) -> Position {
        let columns = &self.as_ref().columns;
        columns
            .segments
            .first()
            .map_or_else(|| position(columns.kind.len()), |segment| segment.root)
    }
}

/// Enumerate the grammar kinds present in ascending code order.
///
/// ```
/// let present = [7.into(),1.into(),7.into()].into_iter().collect();
/// assert!(ryo_tree::tree_read::service::kinds(&present).eq([1.into(),7.into()]));
/// ```
pub fn kinds(set: &KindsPresent) -> impl Iterator<Item = KindBits> + '_ {
    set.as_ref().0.iter().enumerate().flat_map(|(word, mask)| {
        let mut value = u64::from(*mask);
        std::iter::from_fn(move || {
            if value == 0 {
                return None;
            }
            let bit = value.trailing_zeros();
            value &= value - 1;
            match u16::try_from(word * 64 + usize::try_from(bit).unwrap_or_default()) {
                Ok(code) => Some(KindBits::from(code)),
                Err(_) => None,
            }
        })
    })
}

/// Test one grammar vocabulary bit.
#[must_use = "the result identifies whether a grammar kind occurs in this file"]
///
/// ```
/// let set = [329.into()].into_iter().collect();
/// assert_eq!(ryo_tree::tree_read::service::presence_of(&set,329.into()),ryo_tree::Presence::Present);
/// ```
pub fn presence_of(set: &KindsPresent, kind: KindBits) -> Presence {
    let code = usize::from(u16::from(kind));
    if set
        .as_ref()
        .0
        .get(code / 64)
        .is_some_and(|mask| u64::from(*mask) & (1 << (code % 64)) != 0)
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Stop after the first word that both sets contain.
#[must_use = "a present intersection identifies a matching clause candidate"]
///
/// ```
/// let file = [3.into(),9.into()].into_iter().collect();
/// let clause = [9.into()].into_iter().collect();
/// assert_eq!(ryo_tree::tree_read::service::intersects(&file,&clause),ryo_tree::Presence::Present);
/// ```
pub fn intersects(file: &KindsPresent, clause: &KindsPresent) -> Presence {
    if file
        .as_ref()
        .0
        .iter()
        .zip(&clause.as_ref().0)
        .any(|(file_word, clause_word)| u64::from(*file_word) & u64::from(*clause_word) != 0)
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

impl<I> std::fmt::Debug for FileTree<I> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let columns = &self.as_ref().columns;
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&columns.kind.len())
            .field(&columns.topology.nodes)
            .finish()
    }
}

impl FromIterator<KindBits> for KindsPresent {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = KindBits>,
    {
        let mut set = Self::default();
        let words = &mut set.as_mut().0;
        for kind in iter {
            let code = usize::from(u16::from(kind));
            let word = code / 64;
            if words.len() <= word {
                words.resize(word + 1, MaskWord::default());
            }
            if let Some(mask) = words.get_mut(word) {
                *mask = MaskWord::from(u64::from(*mask) | (1 << (code % 64)));
            }
        }
        set
    }
}
