// Compile probes of domain/tree: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use ryo_measure::InstrumentsOff;
use ryo_table::{
    ByteSpan, ColumnIndex, Count, IndexKey, IndexSpare, NameText, Offset, Position, RowCount, RowNumber, NO_SPAN,
};
use ryo_tree::{
    AttachedRoot, ChildOrdinal, Diagnostic, DiagnosticMetadata, ElementForm, ElementSets, EmbeddedSpan, ExpansionId,
    Extent, FieldCode, FieldSet, Implied, KindBits, KindSet, KindsPresent, Locate, LocateService, Place, PlaceBytes,
    Presence, PropertyId, PropertyText, Rootedness, SyntaxAcceptance, TokenText, TreeRead, TreeText,
};

/// Finding 7: the one private index of a position, in place of build 139's `usize::from(Position)` (orphan rule, no
/// `as`); mirrors `fn from(position: Position) -> Self {`
/// @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:35.
fn index(at: Position) -> usize {
    usize::try_from(at.0).unwrap_or(usize::MAX)
}

/// The FileTree's private columns and its per-file lazies as the move writes them (findings 2, 3, 6; L10, L34): plain
/// columns, the start and end probes in `OnceLock<ColumnIndex>`, the attached children and roots in
/// `OnceLock<Vec<..>>`, the probes' spare buffers in a `Mutex<IndexSpare>`; mirrors `pub by_start:
/// RefCell<Option<Index>>,` @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:20.
struct MovedTree {
    kind: Vec<KindBits>,
    parent: Vec<Position>,
    subtree_end: Vec<Position>,
    start: Vec<Offset>,
    end: Vec<Offset>,
    field: Vec<FieldCode>,
    ordinal: Vec<ChildOrdinal>,
    child_range: Vec<(Position, Position)>,
    children: Vec<Position>,
    by_kind: Vec<Vec<Position>>,
    by_field: Vec<Vec<Position>>,
    present: KindsPresent,
    nodes: Count,
    implied: Vec<Position>,
    texts: Vec<u8>,
    decoded: HashMap<Position, (usize, usize)>,
    diagnostics: Vec<(Offset, Offset, (usize, usize), DiagnosticMetadata)>,
    acceptance: SyntaxAcceptance,
    embedded: Vec<EmbeddedSpan>,
    by_start: OnceLock<ColumnIndex>,
    by_end: OnceLock<ColumnIndex>,
    attached: OnceLock<Vec<(Position, Position)>>,
    roots: OnceLock<Vec<AttachedRoot>>,
    spare: Mutex<IndexSpare>,
}

impl MovedTree {
    /// Finding 6: the kind column is `Vec<KindBits>`, so `kind_codes` hands it out with no cast; mirrors `pub fn
    /// kind_codes(table: &NodeTable) -> &[u16] {`
    /// @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1183.
    fn kind_codes(&self) -> &[KindBits] {
        &self.kind
    }

    /// Finding 2, L10, L34: a probe built on its first ask from `&self`, its buffers lent by the FileTree's spare;
    /// mirrors `Index::build(src.len(), |p| u64::from(src[p]))`
    /// @2a207464c:crates/ryo/crates/executor/src/finish.rs:1063.
    fn probe(&self, column: &[Offset]) -> ColumnIndex {
        let mut spare = self.spare.lock().unwrap_or_else(PoisonError::into_inner);
        let key = |row: RowNumber| {
            IndexKey(column.get(usize::try_from(row.0).unwrap_or(usize::MAX)).map_or(u64::MAX, |at| u64::from(at.0)))
        };
        ColumnIndex::build(RowCount(column.len()), key, &mut spare)
    }

    /// Finding 2, L10: `writer` takes the probes and the lazies back for the next file and hands the probes' buffers to
    /// the spare, in place of build 139's Drop into the thread-local; mirrors `impl Drop for Index {`
    /// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3820.
    fn next_file(&mut self) {
        let spare = self.spare.get_mut().unwrap_or_else(PoisonError::into_inner);
        for probe in [self.by_start.take(), self.by_end.take()].into_iter().flatten() {
            probe.give_back(spare);
        }
        self.attached.take();
        self.roots.take();
        self.kind.clear();
        self.parent.clear();
    }

    /// The tree's own text of a record, as `text_of`; mirrors `fn text_of<'t>(table: &'t NodeTable, record:
    /// &DecodedProperty) -> NameText<'t> {`
    /// @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1331.
    fn text(&self, (from, to): (usize, usize)) -> NameText<'_> {
        let bytes = self.texts.get(from..to).unwrap_or_default();
        NameText(std::str::from_utf8(bytes).unwrap_or_default())
    }
}

impl TreeText for MovedTree {
    fn acceptance_of(&self) -> SyntaxAcceptance {
        self.acceptance
    }
    fn decoded_of(&self, at: Position) -> TokenText<'_> {
        self.decoded.get(&at).map_or(TokenText::AsWritten, |range| TokenText::Decoded(self.text(*range)))
    }
    /// L9: the diagnostics read over the private buffers, `message` a `NameText` borrowed from the tree; mirrors
    /// `pub(crate) fn listed(found: &Diagnostics) -> impl Iterator<Item = Diagnostic<'_>> {`
    /// @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/service.rs:49.
    fn diagnostics(&self) -> impl Iterator<Item = Diagnostic<'_>> + '_ {
        self.diagnostics.iter().map(|(start, end, message, metadata)| Diagnostic {
            start: *start,
            end: *end,
            message: self.text(*message),
            metadata: *metadata,
        })
    }
    fn embedded_segments(&self) -> impl Iterator<Item = EmbeddedSpan> + '_ {
        self.embedded.iter().copied()
    }
    fn property_of(&self, _at: Position, _property: PropertyId) -> PropertyText<'_> {
        PropertyText::Unrecorded
    }
    fn syntax_error_count(&self) -> Count {
        Count(self.diagnostics.len())
    }
}

impl TreeRead for MovedTree {
    fn children_of(&self, at: Position) -> &[Position] {
        let (from, to) = self.child_range.get(index(at)).copied().unwrap_or((Position(0), Position(0)));
        self.children.get(index(from)..index(to)).unwrap_or_default()
    }
    /// Finding 3, L10: the parent probe through the listed read, its attached list built on the first ask from `&self`;
    /// mirrors `pub fn child_rows(&self, parent: u64) -> impl Iterator<Item = u32> + '_ {`
    /// @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:80.
    fn child_rows(&self, parent: Position) -> impl Iterator<Item = Position> + '_ {
        let attached = self.attached.get_or_init(|| {
            let mut roots: Vec<(Position, Position)> =
                self.embedded.iter().map(|span| (span.host, span.root)).collect();
            roots.sort_unstable();
            roots
        });
        let from = attached.partition_point(|(host, _)| *host < parent);
        self.children_of(parent)
            .iter()
            .copied()
            .chain(
                attached.get(from..).unwrap_or_default().iter().take_while(move |(host, _)| *host == parent).map(|(_, root)| *root),
            )
            .filter(move |child| *child != parent && self.parent.get(index(*child)) == Some(&parent))
    }
    /// L10: the roots attached after their host closed, with the field each fills; mirrors `pub fn extra_roots(&self)
    /// -> &Vec<(u16, u32)> {` @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:71.
    fn attached_roots(&self) -> &[AttachedRoot] {
        self.roots.get_or_init(|| {
            self.parent
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(at, parent)| *at == index(**parent))
                .map(|(at, parent)| AttachedRoot {
                    field: self.field.get(at).copied().unwrap_or_default(),
                    root: *parent,
                })
                .collect()
        })
    }
    fn element_count(&self) -> Count {
        Count(self.kind.len())
    }
    fn field_of(&self, at: Position) -> FieldCode {
        self.field.get(index(at)).copied().unwrap_or_default()
    }
    fn ids_of_field(&self, field: FieldCode) -> &[Position] {
        self.by_field.get(usize::from(field.0)).map_or(&[], Vec::as_slice)
    }
    fn ids_of_kind(&self, kind: KindBits) -> &[Position] {
        self.by_kind.get(usize::from(kind.0)).map_or(&[], Vec::as_slice)
    }
    fn kind_of(&self, at: Position) -> KindBits {
        self.kind.get(index(at)).copied().unwrap_or(KindBits(0))
    }
    fn node_count(&self) -> Count {
        self.nodes
    }
    fn parent_of(&self, at: Position) -> Position {
        self.parent.get(index(at)).copied().unwrap_or(at)
    }
    fn span_of(&self, at: Position) -> ByteSpan {
        match (self.start.get(index(at)), self.end.get(index(at))) {
            (Some(start), Some(end)) => ByteSpan { start: *start, end: *end },
            _ => NO_SPAN,
        }
    }
    fn subtree_end_of(&self, at: Position) -> Position {
        self.subtree_end.get(index(at)).copied().unwrap_or(at)
    }
    /// Finding 2, L10: the end probe read through the listed `impl Iterator`, a borrow of the `OnceLock`'s index mapped
    /// from the table's rows to positions with no copy; mirrors `if let Some(rows) = idx.get(&v) {`
    /// @2a207464c:crates/ryo/crates/executor/src/finish.rs:1065.
    fn ending_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        let probe = self.by_end.get_or_init(|| self.probe(&self.end));
        probe.get(IndexKey(u64::from(at.0))).0.iter().map(|row| Position(row.0))
    }
    fn form_of(&self, at: Position) -> ElementForm {
        if index(at) < self.nodes.0 { ElementForm::Node } else { ElementForm::Token }
    }
    fn implied_of(&self, at: Position) -> Implied {
        if self.implied.binary_search(&at).is_ok() { Implied::Yes } else { Implied::No }
    }
    fn kinds_present(&self) -> &KindsPresent {
        &self.present
    }
    fn own_end(&self) -> Position {
        self.embedded.first().map_or(Position(u32::try_from(self.kind.len()).unwrap_or(u32::MAX)), |span| span.root)
    }
    /// Finding 2, L10: the start probe, as `ending_at`; mirrors `let cell = if col == 5 { &self.by_start } else {
    /// &self.by_end };` @2a207464c:crates/ryo/crates/executor/src/finish.rs:1060.
    fn starting_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        let probe = self.by_start.get_or_init(|| self.probe(&self.start));
        probe.get(IndexKey(u64::from(at.0))).0.iter().map(|row| Position(row.0))
    }
    fn ordinal_of(&self, at: Position) -> ChildOrdinal {
        self.ordinal.get(index(at)).copied().unwrap_or(ChildOrdinal(0))
    }
}

/// Findings 2, 3: the tree with its lazies stays `Send + Sync`, so a language's `Fillers::File<'f>: Send` holding it
/// and project's `FileProject: Sync` hold; mirrors `pub attached: OnceCell<Vec<(u32, u32)>>,`
/// @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:25.
fn moved_tree_is_send_and_sync() {
    fn shared<T: Send + Sync>() {}
    shared::<MovedTree>();
    shared::<ryo_tree::FileTree>();
}

/// Finding 2: a native Location read and a Child read through `PlanInputs::Tree: TreeRead`, the rows extended into the
/// operator's list; mirrors `out.extend(self.child_rows(v).filter(|c| *c < lim));`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:1056.
fn native_reads<T: TreeRead>(tree: &T, at: Offset, parent: Position, limit: Position, out: &mut Vec<Position>) {
    out.extend(tree.starting_at(at));
    out.extend(tree.ending_at(at));
    out.extend(tree.child_rows(parent).filter(|child| *child < limit));
}

/// L10 proof; mirrors `for &(f, id) in file.extra_roots() {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/cold_bucket.rs:202.
fn c<T: TreeRead>(t: &T, p: Position) -> usize {
    t.child_rows(p).count() + t.attached_roots().len()
}

/// Finding 4, L11 proof: the screen's kind walk through `kinds_present`; mirrors `kinds_present(tree).0.iter()`
/// @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:390.
fn n<T: TreeRead>(tree: &T) -> usize {
    tree.kinds_present().kinds().count()
}

/// Finding 4, L11: python's table laws ask one kind's presence; mirrors `present.0`
/// @2a207464c:crates/ryo/languages/python/src/fixtures/table_laws.rs:159.
fn has(present: &KindsPresent, kind: KindBits) -> bool {
    present.presence_of(kind) == Presence::Present
}

/// Finding 8: `ElementSets` public with typed fields, written and updated as the structured writer does; mirrors
/// `columns.sets.push(super::types::ElementSets {`
/// @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:136.
fn element_sets(parent_kind: KindBits, kind: KindBits, field: FieldCode) -> ElementSets {
    let mut sets = ElementSets {
        child_kinds: KindSet([0; 4]),
        child_fields: FieldSet([0; 2]),
        parent_kind,
        root: Rootedness::Child,
    };
    if let Some(word) = sets.child_kinds.0.get_mut(usize::from(kind.0) / 64) {
        *word |= 1 << (kind.0 % 64);
    }
    if let Some(word) = sets.child_fields.0.get_mut(usize::from(field.0) / 64) {
        *word |= 1 << (field.0 % 64);
    }
    sets
}

/// Finding 7, L12: the `Default` the moved engine derives and `enter_unlocated_node`'s absent span; mirrors `use
/// ryo_relations::domain::relations::constants::NO_SPAN;`
/// @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:354.
fn defaults() -> (PropertyId, SyntaxAcceptance, KindsPresent, FieldCode, Extent, ExpansionId, KindSet, ByteSpan) {
    (
        PropertyId::default(),
        SyntaxAcceptance::default(),
        KindsPresent::default(),
        FieldCode::default(),
        Extent::default(),
        ExpansionId::default(),
        KindSet::default(),
        NO_SPAN,
    )
}

/// L12 proof (consumed): the absent span is the table's word; mirrors
/// `pub const NO_SPAN: Span = Span {` @2a207464c:crates/ryo/crates/relations/src/domain/relations/constants.rs:181.
const S: ByteSpan = ryo_table::NO_SPAN;

/// L34 proof (consumed); mirrors `pub fn get(&self, k: &u64) -> Option<&[u32]> {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3901.
fn g(i: &ColumnIndex) -> usize {
    i.get(IndexKey(0)).0.len()
}

/// Finding 11, L14 proof (consumed): one `Locate` per file id kept across a batch, cloned from the injected one;
/// mirrors `row.locate(&path, None, bytes, coordinates.entry(id).or_default())?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:294.
fn k<L: Locate + Clone + Send + Sync>(l: &L) -> L {
    l.clone()
}

/// Finding 11, L14: project's per-file-id map over the concrete service, and execute's one per worker with `next_file`;
/// mirrors `coordinates: &mut HashMap<usize, l::contract::FindingCoordinates>,`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:286.
fn place_rows(rows: &[(usize, Offset)], bytes: &HashMap<usize, Vec<u8>>) -> usize {
    let injected = LocateService::new(InstrumentsOff::new());
    let mut kept: HashMap<usize, LocateService<InstrumentsOff>> = HashMap::new();
    let mut placed = 0;
    for (file, at) in rows {
        let Some(file_bytes) = bytes.get(file) else { continue };
        let locate = kept.entry(*file).or_insert_with(|| k(&injected));
        if let Place::At { .. } = locate.place_of(PlaceBytes(file_bytes), *at) {
            placed += 1;
        }
    }
    let mut worker = injected.clone();
    for file_bytes in bytes.values() {
        worker.next_file();
        if let Place::At { .. } = worker.place_of(PlaceBytes(file_bytes), Offset(0)) {
            placed += 1;
        }
    }
    placed
}
