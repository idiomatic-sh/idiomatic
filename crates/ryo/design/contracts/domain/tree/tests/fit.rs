// Compile probes of domain/tree: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use instrumentation::{Instruments, OutcomeName, PointName, MeasurementCount};
use ryo_table::{
    ByteSpan, ColumnIndex, Count, IndexBuilder, IndexKey, IndexSpare, NO_SPAN, NameText, Offset, Position,
};
use ryo_tree::{
    AttachedRoot, ChildOrdinal, Diagnostic, DiagnosticMetadata, ElementForm, ElementSets, EmbeddedSpan,
    ExpansionId, Extent, FieldCode, Implied, KindBits, KindSet, KindsPresent, Locate, LocateService, Place,
    PlaceBytes, Presence, PropertyId, PropertyText, Rootedness, SyntaxAcceptance, TokenText, TreeRead, TreeText,
    TreeWrite,
};

/// Finding 7: the one private index of a position, in place of build 139's `usize::from(Position)` (orphan rule, no
/// `as`); mirrors `fn from(position: Position) -> Self {`
/// @2a207464c:crates/ryo/crates/relations/src/domain/relations/types.rs:36.
fn index(at: Position) -> usize {
    usize::try_from(u32::from(at)).unwrap_or(usize::MAX)
}

/// The FileTree's private columns and its per-file lazies as the move writes them (findings 2, 3, 6; L10, L34): plain
/// columns, the start and end probes in `OnceLock<ColumnIndex>`, the attached children and roots in
/// `OnceLock<Vec<..>>`, the probes' spare buffers in a `Mutex<IndexSpare>`; mirrors `pub by_start:
/// RefCell<Option<Index>>,` @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:20.
struct MovedTree {
    indexes: IndexBuilder<PointLog>,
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
    decoded: Vec<(Position, (Offset, Offset))>,
    visible: Option<usize>,
    properties: Vec<((Position, PropertyId), (Offset, Offset))>,
    diagnostic_text: Vec<u8>,
    diagnostics: Vec<(Offset, Offset, (usize, usize), DiagnosticMetadata)>,
    acceptance: SyntaxAcceptance,
    embedded: Vec<(EmbeddedSpan, Position)>,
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
        &self.kind[..usize::from(self.element_count())]
    }

    /// Finding 2, L10, L34: a probe built on its first ask from `&self`, its buffers lent by the FileTree's spare;
    /// mirrors `Index::build(src.len(), |p| u64::from(src[p]))`
    /// @2a207464c:crates/ryo/crates/executor/src/finish.rs:1064.
    fn probe(&self, column: &[Offset]) -> ColumnIndex {
        let mut spare = self.spare.lock().unwrap_or_else(PoisonError::into_inner);
        let keys = column.iter().map(|at| IndexKey::from(u64::from(u32::from(*at))));
        self.indexes.build(keys, &mut spare)
    }

    /// Finding 2, L10: `writer` takes the probes and the lazies back for the next file and hands the probes' buffers to
    /// the spare, in place of build 139's Drop into the thread-local; mirrors `impl Drop for Index {`
    /// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3816.
    fn invalidate_indexes(&mut self) {
        let spare = self.spare.get_mut().unwrap_or_else(PoisonError::into_inner);
        for probe in [self.by_start.take(), self.by_end.take()].into_iter().flatten() {
            ryo_table::row_lookup::service::give_back(probe, spare);
        }
        self.attached.take();
        self.roots.take();
    }

    /// The tree's own text of a record, as `text_of`; mirrors `fn text_of<'t>(table: &'t NodeTable, record:
    /// &DecodedProperty) -> NameText<'t> {`
    /// @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:1332.
    fn text(&self, (from, to): (Offset, Offset)) -> NameText<'_> {
        let from = usize::try_from(u32::from(from)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(to)).unwrap_or(usize::MAX);
        let bytes = self.texts.get(from..to).unwrap_or_default();
        NameText::from(std::str::from_utf8(bytes).unwrap_or_default())
    }
}

impl TreeText for MovedTree {
    fn acceptance_of(&self) -> SyntaxAcceptance {
        self.acceptance
    }
    fn decoded_of(&self, at: Position) -> TokenText<'_> {
        self.decoded
            .binary_search_by_key(&at, |record| record.0)
            .map_or(TokenText::AsWritten, |i| TokenText::Decoded(self.text(self.decoded[i].1)))
    }
    /// L9: the diagnostics read over the private buffers, `message` a `NameText` borrowed from the tree; mirrors
    /// `pub(crate) fn listed(found: &Diagnostics) -> impl Iterator<Item = Diagnostic<'_>> {`
    /// @2a207464c:crates/ryo/crates/language/src/domain/diagnostics/service.rs:49.
    fn diagnostics(&self) -> impl Iterator<Item = Diagnostic<'_>> + '_ {
        self.diagnostics
            .iter()
            .map(|(start, end, message, metadata)| Diagnostic {
                start: *start,
                end: *end,
                message: NameText::from(
                    std::str::from_utf8(self.diagnostic_text.get(message.0..message.1).unwrap_or_default())
                        .unwrap_or_default(),
                ),
                metadata: *metadata,
            })
    }
    fn embedded_segments(&self) -> impl Iterator<Item = EmbeddedSpan> + '_ {
        self.embedded.iter().map(|(span, _)| *span)
    }
    fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_> {
        self.properties
            .binary_search_by_key(&(at, property), |record| record.0)
            .map_or(PropertyText::Unrecorded, |i| {
                PropertyText::Recorded(self.text(self.properties[i].1))
            })
    }
    fn syntax_error_count(&self) -> Count {
        Count::from(self.diagnostics.len())
    }
}

impl TreeRead for MovedTree {
    fn children_of(&self, at: Position) -> &[Position] {
        let (from, to) = self
            .child_range
            .get(index(at))
            .copied()
            .unwrap_or((Position::from(0), Position::from(0)));
        self.children.get(index(from)..index(to)).unwrap_or_default()
    }
    /// Finding 3, L10: the parent probe through the listed read, its attached list built on the first ask from `&self`;
    /// mirrors `pub fn child_rows(&self, parent: u64) -> impl Iterator<Item = u32> + '_ {`
    /// @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:80.
    fn child_rows(&self, parent: Position) -> impl Iterator<Item = Position> + '_ {
        let attached = self.attached.get_or_init(|| {
            let mut roots: Vec<(Position, Position)> =
                self.embedded.iter().map(|(span, _)| (span.host, span.root)).collect();
            roots.sort_unstable();
            roots
        });
        let from = attached.partition_point(|(host, _)| *host < parent);
        self.children_of(parent)
            .iter()
            .copied()
            .chain(
                attached
                    .get(from..)
                    .unwrap_or_default()
                    .iter()
                    .take_while(move |(host, _)| *host == parent)
                    .map(|(_, root)| *root),
            )
            .filter(move |child| *child != parent && self.parent.get(index(*child)) == Some(&parent))
    }
    /// L10: the nonzero self-parented positions, with the field each fills; mirrors `pub fn extra_roots(&self)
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
        Count::from(self.visible.unwrap_or(self.kind.len()))
    }
    fn field_of(&self, at: Position) -> FieldCode {
        self.field.get(index(at)).copied().unwrap_or_default()
    }
    fn ids_of_field(&self, field: FieldCode) -> &[Position] {
        let ids: &[Position] = self.by_field
            .get(usize::from(u16::from(field)))
            .map_or(&[], Vec::as_slice);
        self.visible.map_or(ids, |limit| &ids[..ids.partition_point(|id| index(*id) < limit)])
    }
    fn ids_of_kind(&self, kind: KindBits) -> &[Position] {
        let ids: &[Position] = self.by_kind
            .get(usize::from(u16::from(kind)))
            .map_or(&[], Vec::as_slice);
        self.visible.map_or(ids, |limit| &ids[..ids.partition_point(|id| index(*id) < limit)])
    }
    fn kind_of(&self, at: Position) -> KindBits {
        self.kind.get(index(at)).copied().unwrap_or(KindBits::from(0))
    }
    fn node_count(&self) -> Count {
        self.nodes
    }
    fn parent_of(&self, at: Position) -> Position {
        self.parent.get(index(at)).copied().unwrap_or(at)
    }
    fn span_of(&self, at: Position) -> ByteSpan {
        match (self.start.get(index(at)), self.end.get(index(at))) {
            (Some(start), Some(end)) => ByteSpan {
                start: *start,
                end: *end,
            },
            _ => ByteSpan {
                start: Offset::from(0),
                end: Offset::from(0),
            },
        }
    }
    fn subtree_end_of(&self, at: Position) -> Position {
        self.subtree_end
            .get(index(at))
            .copied()
            .unwrap_or_else(|| Position::from(u32::from(at).saturating_add(1)))
    }
    /// Finding 2, L10: the end probe read through the listed `impl Iterator`, a borrow of the `OnceLock`'s index mapped
    /// from the table's rows to positions with no copy; mirrors `if let Some(rows) = idx.get(&v) {`
    /// @2a207464c:crates/ryo/crates/executor/src/finish.rs:1066.
    fn ending_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        let probe = self.by_end.get_or_init(|| self.probe(&self.end));
        ryo_table::row_lookup::service::get(probe, IndexKey::from(u64::from(u32::from(at))))
            .0
            .iter()
            .map(|row| Position::from(u32::from(*row)))
    }
    fn form_of(&self, at: Position) -> ElementForm {
        let token = if at < self.own_end() {
            index(at) >= usize::from(self.nodes)
        } else {
            let after = self.embedded.partition_point(|(segment, _)| segment.root <= at);
            after.checked_sub(1).is_some_and(|i| at >= self.embedded[i].1)
        };
        if token { ElementForm::Token } else { ElementForm::Node }
    }
    fn implied_of(&self, at: Position) -> Implied {
        if self.implied.binary_search(&at).is_ok() {
            Implied::Yes
        } else {
            Implied::No
        }
    }
    fn kinds_present(&self) -> &KindsPresent {
        &self.present
    }
    fn own_end(&self) -> Position {
        self.embedded.first().map_or(
            Position::from(u32::try_from(usize::from(self.element_count())).unwrap_or(u32::MAX)),
            |(span, _)| span.root,
        )
    }
    /// Finding 2, L10: the start probe, as `ending_at`; mirrors `let cell = if col == 5 { &self.by_start } else {
    /// &self.by_end };` @2a207464c:crates/ryo/crates/executor/src/finish.rs:1060.
    fn starting_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        let probe = self.by_start.get_or_init(|| self.probe(&self.start));
        ryo_table::row_lookup::service::get(probe, IndexKey::from(u64::from(u32::from(at))))
            .0
            .iter()
            .map(|row| Position::from(u32::from(*row)))
    }
    fn ordinal_of(&self, at: Position) -> ChildOrdinal {
        self.ordinal.get(index(at)).copied().unwrap_or(ChildOrdinal::from(0))
    }
}

/// Findings 2, 3: the tree with its lazies stays `Send + Sync`, so a language's `Fillers::File<'f>: Send` holding it
/// and project's `FileProject: Sync` hold; mirrors `pub attached: OnceCell<Vec<(u32, u32)>>,`
/// @2a207464c:crates/ryo/crates/executor/src/finish/file_version.rs:25.
fn moved_tree_is_send_and_sync() {
    fn shared<T: Send + Sync>() {}
    shared::<MovedTree>();
    shared::<ryo_tree::FileTree>();
    shared::<ryo_tree::FileTreeWriter<'static>>();
}

/// Finding 2: a native Location read and a Child read through `PlanInputs::Tree: TreeRead`, the rows extended into the
/// operator's list; mirrors `out.extend(self.child_rows(v).filter(|c| *c < lim));`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:1056.
fn native_reads<T: TreeRead>(tree: &T, at: Offset, parent: Position, limit: Position, out: &mut Vec<Position>) {
    out.extend(tree.starting_at(at));
    out.extend(tree.ending_at(at));
    out.extend(tree.child_rows(parent).filter(|child| *child < limit));
}

/// L10 proof; mirrors `.chain(f.extra_roots().iter().copied())`
/// @2a207464c:crates/ryo/crates/executor/src/finish/cold_bucket.rs:202.
fn c<T: TreeRead>(t: &T, p: Position, code: FieldCode, limit: Position) -> usize {
    let ids = t.ids_of_field(code);
    t.child_rows(p).count()
        + t.attached_roots()
            .iter()
            .filter(|r| r.field == code && r.root < limit && ids.binary_search(&r.root).is_ok())
            .count()
}

/// Finding 4, L11 proof: the screen's kind walk through `kinds_present`; mirrors `kinds_present(tree).0.iter()`
/// @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:390.
fn n<T: TreeRead>(tree: &T) -> usize {
    ryo_tree::tree_read::service::kinds(tree.kinds_present()).count()
}

/// Finding 4, L11: python's table laws ask one kind's presence; mirrors `present.0`
/// @2a207464c:crates/ryo/languages/python/src/fixtures/table_laws.rs:159.
fn has(present: &KindsPresent, kind: KindBits) -> bool {
    ryo_tree::tree_read::service::presence_of(present, kind) == Presence::Present
}

/// Finding 8: `ElementSets` public with typed fields, written and updated as the structured writer does; mirrors
/// `columns.sets.push(super::types::ElementSets {`
/// @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:136.
fn element_sets(
    sets: &mut Vec<ElementSets>,
    kinds: &[KindBits],
    id: Position,
    parent: Position,
    kind: KindBits,
    field: FieldCode,
) {
    let root = id == parent;
    let parent_kind = if root {
        kind
    } else {
        kinds.get(index(parent)).copied().unwrap_or_default()
    };
    sets.push(ElementSets {
        parent_kind,
        root: if root { Rootedness::Root } else { Rootedness::Child },
        ..Default::default()
    });
    if !root && let Some(parent_set) = sets.get_mut(index(parent)) {
        let code = u16::from(kind);
        if let Some(word) = parent_set.child_kinds.0.get_mut(usize::from(code) / 64) {
            *word = (u64::from(*word) | 1 << (code % 64)).into();
        }
        let code = u16::from(field);
        if let Some(word) = parent_set.child_fields.0.get_mut(usize::from(code) / 64) {
            *word = (u64::from(*word) | 1 << (code % 64)).into();
        }
    }
}

/// Finding 7, L12: the `Default` the moved engine derives and `enter_unlocated_node`'s absent span; mirrors `use
/// ryo_relations::domain::relations::constants::NO_SPAN;`
/// @2a207464c:crates/ryo/crates/language/src/domain/node_table/service.rs:354.
fn defaults() -> (
    PropertyId,
    SyntaxAcceptance,
    KindsPresent,
    FieldCode,
    Extent,
    ExpansionId,
    KindSet,
    ByteSpan,
) {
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
    let injected = LocateService::new(PointLog::default());
    let mut kept: HashMap<usize, LocateService<PointLog>> = HashMap::new();
    let mut placed = 0;
    for (file, at) in rows {
        let Some(file_bytes) = bytes.get(file) else { continue };
        let locate = kept.entry(*file).or_insert_with(|| k(&injected));
        if let Place::At { .. } = locate.place_of(PlaceBytes::from(file_bytes.as_slice()), *at) {
            placed += 1;
        }
    }
    let mut worker = injected.clone();
    for file_bytes in bytes.values() {
        worker.next_file();
        if let Place::At { .. } = worker.place_of(PlaceBytes::from(file_bytes.as_slice()), Offset::from(0)) {
            placed += 1;
        }
    }
    placed
}

/// Records generic traversal calls in this probe so ordering can be asserted.
#[derive(Default)]
struct CallLog(Vec<&'static str>);

impl TreeWrite for CallLog {
    fn diagnose(&mut self, _: Offset, _: Offset, _: NameText<'_>) {
        self.0.push("diagnose");
    }

    fn enter_node(&mut self, _: KindBits, _: FieldCode, _: Offset) {
        self.0.push("enter_node");
    }

    fn enter_implied_node(&mut self, _: KindBits, _: FieldCode) {
        self.0.push("enter_implied_node");
    }

    fn leave_node(&mut self, _: Offset) {
        self.0.push("leave_node");
    }

    fn node_property(&mut self, _: PropertyId, _: NameText<'_>) {
        self.0.push("node_property");
    }

    fn token(&mut self, _: KindBits, _: FieldCode, _: Offset, _: Offset) {
        self.0.push("token");
    }

    fn decoded_token(&mut self, _: KindBits, _: FieldCode, _: Offset, _: Offset, _: NameText<'_>) {
        self.0.push("decoded_token");
    }

    fn diagnose_with_metadata(&mut self, _: Offset, _: Offset, _: NameText<'_>, _: DiagnosticMetadata) {
        self.0.push("diagnose_with_metadata");
    }

    fn embed(&mut self, host: Position, _: ryo_tree::EmbeddedText<'_>) -> ryo_tree::EmbeddedRoot {
        self.0.push("embed");
        ryo_tree::EmbeddedRoot(host)
    }

    fn enter_unlocated_node(&mut self, _: KindBits, _: FieldCode) {
        self.0.push("enter_unlocated_node");
    }

    fn node_property_fmt(&mut self, _: PropertyId, _: std::fmt::Arguments<'_>) -> std::fmt::Result {
        self.0.push("node_property_fmt");
        Ok(())
    }

    fn set_syntax_acceptance(&mut self, _: SyntaxAcceptance) {
        self.0.push("set_syntax_acceptance");
    }
}

/// Boundary and direction observed by the per-file locator.
#[derive(Debug, PartialEq, Eq)]
enum SpanEvent {
    Entered(PointName),
    Left(PointName),
}

/// Point and counters emitted by the indexed tree operation.
struct CompletedSpan {
    point: PointName,
    counts: Vec<MeasurementCount>,
}

/// Records entry and exit order across locator clones for the per-file assertions.
#[derive(Clone, Default)]
struct PointLog {
    events: std::sync::Arc<Mutex<Vec<SpanEvent>>>,
    counts: std::sync::Arc<Mutex<Vec<CompletedSpan>>>,
}

impl Instruments for PointLog {
    type Start = PointName;

    fn enter(&self, name: PointName) -> PointName {
        self.events.lock().unwrap().push(SpanEvent::Entered(name));
        name
    }

    fn leave(&self, name: PointName, counts: &[MeasurementCount]) {
        self.counts.lock().unwrap().push(CompletedSpan { point: name, counts: counts.to_vec() });
        self.events.lock().unwrap().push(SpanEvent::Left(name));
    }

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// Check the helper at static dispatch and the complete concrete walk, as go walk/contract.rs:80-83.
fn traversal_and_walk(tree: &mut ryo_tree::FileTree) {
    fn traversal<W: ryo_tree::TreeWrite>(writer: &mut W) {
        writer.enter_node(KindBits::from(0), FieldCode::from(0), Offset::from(0));
        writer.token(KindBits::from(1), FieldCode::from(0), Offset::from(0), Offset::from(1));
        writer.leave_node(Offset::from(1));
    }
    let mut recorder = CallLog::default();
    traversal(&mut recorder);
    assert_eq!(
        recorder.0,
        ["enter_node", "token", "leave_node"]
    );
    let mut writer = ryo_tree::tree_write::service::writer(tree, Count::from(2));
    traversal(&mut writer);
    ryo_tree::tree_write::service::classify_written_fields(&mut writer, |partial, id| {
        let _hits = partial.starting_at(Offset::from(0)).count();
        let _roots = partial.attached_roots().len();
        partial.field_of(id)
    });
    writer.embed(
        Position::from(0),
        ryo_tree::EmbeddedText {
            text: NameText::from("x"),
            mapping: ryo_tree::EmbeddedMapping::WholeHost,
        },
    );
    traversal(&mut writer);
    let read = ryo_tree::tree_write::service::finished(&mut writer);
    assert_eq!(read.node_count(), Count::from(1));
    for (id, form) in [
        ElementForm::Node,
        ElementForm::Token,
        ElementForm::Node,
        ElementForm::Token,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(read.form_of(Position::from(u32::try_from(id).unwrap())), form);
    }
    assert!(matches!(read.decoded_of(Position::from(3)), TokenText::Decoded(t) if <&str>::from(t) == "x"));
    assert!(read.starting_at(Offset::from(0)).any(|id| id == Position::from(3)));
}

/// M1.3 and finding 13: a refused placement precedes the line-start fill (coordinates.rs:17-22).
fn points() {
    let kit = PointLog::default();
    let mut locate = LocateService::new(kit.clone());
    let bytes = PlaceBytes::from(&b"x"[..]);
    let reset = instrumentation::point_literal(b"tree.locate.next_file");
    let fill = instrumentation::point_literal(b"tree.locate.line_starts");
    for file in 0..2 {
        locate.next_file();
        assert!(matches!(locate.place_of(bytes, Offset::from(2)), Place::Missing));
        assert_eq!(kit.events.lock().unwrap().len(), 4 * file + 2);
        for _ in 0..2 {
            assert!(matches!(locate.place_of(bytes, Offset::from(1)), Place::At { .. }));
        }
        assert_eq!(kit.events.lock().unwrap()[4 * file..],
            [SpanEvent::Entered(reset), SpanEvent::Left(reset), SpanEvent::Entered(fill), SpanEvent::Left(fill)]);
    }
}

/// Relations initializes its diagnostic id base in constants.rs:106 at build 139.
const DIAGNOSTIC_BASE: ChildOrdinal = ryo_tree::tree_read::service::child_ordinal_from_le_bytes(0x8000_0000u32.to_le_bytes());

/// M1.5 and M2.113: static fixture values may be constructed in a const context.
const fn fixture_points() -> (instrumentation::PointName, ryo_tree::Line, ryo_tree::LineColumn) {
    (
        instrumentation::point_literal(b"tree.locate.line_starts"),
        ryo_tree::locate::service::line_from_le_bytes(1u32.to_le_bytes()),
        ryo_tree::locate::service::line_column_from_le_bytes(2u32.to_le_bytes()),
    )
}

/// M1.6: the location's halves preserve their raw offset through the public conversions.
fn place_half(raw: u32, bytes: PlaceBytes<'_>) -> Place {
    let at = Offset::from(u32::from(ryo_table::Half::from(raw)));
    LocateService::new(PointLog::default()).place_of(bytes, at)
}

/// Finding 6: explicit and logical bytes enter the same private pending range (service.rs:556-566,594).
fn pending_text(
    texts: &mut Vec<u8>,
    explicit: Option<ByteSpan>,
    logical: Option<&str>,
    span: ByteSpan,
) -> Option<ByteSpan> {
    explicit.or_else(|| {
        let bytes = logical?
            .as_bytes()
            .get(usize::try_from(u32::from(span.start)).ok()?..usize::try_from(u32::from(span.end)).ok()?)?;
        let start = Offset::from(u32::try_from(texts.len()).unwrap_or(u32::MAX));
        texts.extend_from_slice(bytes);
        Some(ByteSpan {
            start,
            end: Offset::from(u32::try_from(texts.len()).unwrap_or(u32::MAX)),
        })
    })
}

/// Inspect missing IDs and repeated writes through the concrete writer (service.rs:660-680,999,1076).
fn properties_and_missing(tree: &mut ryo_tree::FileTree) -> std::fmt::Result {
    let mut w = ryo_tree::tree_write::service::writer(tree, Count::from(1));
    let key = PropertyId::default();
    w.node_property_fmt(key, format_args!("ignored"))?;
    w.enter_implied_node(KindBits::from(0), FieldCode::default());
    w.node_property(key, NameText::from("first"));
    w.node_property_fmt(key, format_args!("second"))?;
    let finished = ryo_tree::tree_write::service::finished(&mut w);
    assert!(
        matches!(finished.property_of(Position::from(0), key), PropertyText::Recorded(t)
        if <&str>::from(t) == "second")
    );
    assert_eq!(
        finished.span_of(Position::from(10)),
        ByteSpan {
            start: Offset::from(0),
            end: Offset::from(0)
        }
    );
    assert_eq!(finished.subtree_end_of(Position::from(10)), Position::from(11));
    Ok(())
}

/// Findings 4 and 20: public presence checks and resetting an indexed file, node_table/service.rs:55-77,216-237.
fn reopen_tree(tree: &mut ryo_tree::FileTree) {
    for kind in [329u16, 3] {
        let mut writer = ryo_tree::tree_write::service::writer(tree, Count::from(4));
        writer.enter_node(KindBits::from(kind), FieldCode::default(), Offset::from(0));
        writer.leave_node(Offset::from(1));
        let read = ryo_tree::tree_write::service::finished(&mut writer);
        assert!(ryo_tree::tree_read::service::kinds(read.kinds_present()).eq([KindBits::from(kind)]));
        assert_eq!(
            ryo_tree::tree_read::service::presence_of(read.kinds_present(), KindBits::from(329)) == Presence::Present,
            kind == 329
        );
        assert!(read.starting_at(Offset::from(0)).eq([Position::from(0)]));
        assert!(read.ending_at(Offset::from(1)).eq([Position::from(0)]));
    }
}

/// Source service.rs:1131,1161,1184,1328,1362 reads the visible prefix and binary-searches sorted text records.
fn limited_reads(tree: &mut MovedTree) {
    let ids = [Position::from(0), Position::from(1)];
    tree.kind = vec![KindBits::default(); 2];
    tree.by_kind = vec![ids.to_vec()];
    tree.by_field = vec![ids.to_vec()];
    tree.texts = b"x".to_vec();
    tree.decoded = vec![(ids[1], (Offset::from(0), Offset::from(1)))];
    assert!(matches!(tree.decoded_of(ids[0]), TokenText::AsWritten));
    assert!(matches!(tree.decoded_of(ids[1]), TokenText::Decoded(t) if <&str>::from(t) == "x"));
    for (limit, expected) in [(None, 2), (Some(1), 1)] {
        tree.visible = limit;
        assert_eq!(tree.element_count(), Count::from(expected));
        assert_eq!(tree.kind_codes().len(), expected);
        assert_eq!(tree.ids_of_kind(KindBits::default()), &ids[..expected]);
        assert_eq!(tree.ids_of_field(FieldCode::default()), &ids[..expected]);
    }
    let _ = tree.starting_at(Offset::from(0)).count();
    tree.invalidate_indexes();
    assert!(tree.by_start.get().is_none());
}

/// The prepared clause meets the file in word two, as file_skip.rs:99 tests zipped words.
fn clause_intersection() {
    let mut tree: ryo_tree::FileTree = Default::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(66));
    writer.enter_node(KindBits::from(65), FieldCode::default(), Offset::from(0));
    writer.leave_node(Offset::from(1));
    let file = ryo_tree::tree_write::service::finished(&mut writer).kinds_present();
    for (codes, expected) in [([3, 65], Presence::Present), ([3, 64], Presence::Absent)] {
        let clause = codes.into_iter().map(KindBits::from).collect::<KindsPresent>();
        assert_eq!(ryo_tree::tree_read::service::intersects(file, &clause), expected);
    }
}

/// Read the accepted two-element file through FileTree and its public TreeText interface.
fn reads_written_file() {
    let mut tree = ryo_tree::FileTree::<instrumentation::Off>::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(66));
    writer.enter_node(KindBits::from(3), FieldCode::default(), Offset::from(0));
    writer.decoded_token(KindBits::from(65), FieldCode::from(1), Offset::from(0), Offset::from(1), NameText::from("x"));
    writer.leave_node(Offset::from(1));
    writer.set_syntax_acceptance(SyntaxAcceptance::Accepted);
    let tree = ryo_tree::tree_write::service::finished(&mut writer);
    assert_eq!(tree.ordinal_of(Position::from(1)), ChildOrdinal::from(0));
    mod author {
        pub use ryo_tree::TreeText;
    }
    assert!(matches!(author::TreeText::decoded_of(tree, Position::from(1)), TokenText::Decoded(t)
        if <&str>::from(t) == "x"));
    assert_eq!(tree.acceptance_of(), SyntaxAcceptance::Accepted);
    assert_eq!(tree.element_count(), Count::from(2));
    assert_eq!(tree.children_of(Position::from(0)), &[Position::from(1)]);
    assert!(tree.diagnostics().next().is_none());
    assert!(tree.embedded_segments().next().is_none());
}

/// Core finish/service.rs:38-58 places a clamped byte offset through the public coordinate conversions.
fn placed(bytes: PlaceBytes<'_>, starts: &[u32], at: Offset) -> Place {
    let source: &[u8] = bytes.into();
    let raw = u32::from(at);
    if u64::from(raw) > u64::try_from(source.len()).unwrap_or(u64::MAX) {
        return Place::Missing;
    }
    let line = starts.partition_point(|start| *start <= raw).saturating_sub(1);
    let begin = usize::try_from(starts.get(line).copied().unwrap_or(0)).unwrap_or(0).min(source.len());
    let end = usize::try_from(raw).unwrap_or(usize::MAX).clamp(begin, source.len());
    let column = String::from_utf8_lossy(&source[begin..end]).chars().count();
    Place::At {
        line: ryo_tree::Line::from(u32::try_from(line).unwrap_or(u32::MAX).saturating_add(1)),
        column: ryo_tree::LineColumn::from(u32::try_from(column).unwrap_or(u32::MAX).saturating_add(1)),
    }
}

/// Two queries share the parent kit and initialize a single real table index.
#[test]
fn lazy_tree_index_reports_its_actual_table_counters() {
    let instruments = PointLog::default();
    let tree = MovedTree {
        indexes: IndexBuilder::new(instruments.clone()),
        start: vec![Offset::from(9), Offset::from(8), Offset::from(9)],
        kind: Default::default(),
        parent: Default::default(),
        subtree_end: Default::default(),
        end: Default::default(),
        field: Default::default(),
        ordinal: Default::default(),
        child_range: Default::default(),
        children: Default::default(),
        by_kind: Default::default(),
        by_field: Default::default(),
        present: Default::default(),
        nodes: Default::default(),
        implied: Default::default(),
        texts: Default::default(),
        decoded: Default::default(),
        visible: Default::default(),
        properties: Default::default(),
        diagnostic_text: Default::default(),
        diagnostics: Default::default(),
        acceptance: Default::default(),
        embedded: Default::default(),
        by_start: Default::default(),
        by_end: Default::default(),
        attached: Default::default(),
        roots: Default::default(),
        spare: Default::default(),
    };
    for _ in 0..2 {
        assert_eq!(tree.starting_at(Offset::from(9)).map(u32::from).collect::<Vec<_>>(), [0, 2]);
    }
    let observed = instruments.counts.lock().unwrap();
    assert_eq!(observed.len(), 1);
    let CompletedSpan { point, counts } = &observed[0];
    assert_eq!(<&str>::from(*point), "table.row_lookup.build");
    let quantities: Vec<_> = counts.iter().map(|count| (<&str>::from(count.name), u64::from(count.value))).collect();
    assert_eq!(quantities, [("rows_in", 3), ("rows_out", 3)]);
}
