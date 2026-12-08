//! Fill the reusable columns, assign node positions first and resolve queued token positions on closing each segment.

use super::interface::TreeWrite;
use super::schema::{append_text, attach_node, close_node, close_segment, invalidate, resume};
use super::types::{Completion, FileTreeWriter, PendingToken, Segment, Structure};
use crate::numbering::{interface::Numbering as _, service::list};
use crate::tree_read::schema::position;
use crate::tree_read::types::{
    DiagnosticMetadata, DiagnosticPhase, EmbeddedRoot, EmbeddedText, FieldCode, FileTree, KindBits,
    KindSet, MaskWord, PropertyId, PropertyKey, ReportRecord, SyntaxAcceptance, TreeImpact,
};
use ryo_table::{ByteSpan, Count, NO_SPAN, NameText, Offset, Position};
use std::fmt::{self, Write as _};

use super::constants::UNSPECIFIED;
use crate::tree_read::schema::TextRecord;

/// Begin a parser pass, preserving the previous file's column capacity.
///
/// ```
/// use ryo_tree::{FileTree, TreeRead as _, TreeWrite as _, tree_write::service::{finished,writer}};
/// let mut tree=FileTree::default(); let mut sink=writer(&mut tree, 8.into());
/// sink.enter_node(7.into(),0.into(),0.into()); sink.leave_node(1.into());
/// assert_eq!(finished(&mut sink).kind_of(0.into()), 7.into());
/// ```
pub fn writer<I>(tree: &mut FileTree<I>, kinds: Count) -> FileTreeWriter<'_, I>
where
    I: instrumentation::Instruments,
{
    let columns = &mut tree.columns;
    invalidate(columns);
    columns.kind.clear();
    columns.topology.parent.clear();
    columns.field.clear();
    columns.topology.span.clear();
    columns.topology.subtree_end.clear();
    columns.ordinal.clear();
    columns.topology.child_range.clear();
    columns.topology.children.clear();
    columns.topology.nodes = Count::from(0);
    columns.topology.by_kind.iter_mut().for_each(Vec::clear);
    columns.topology.by_field.iter_mut().for_each(Vec::clear);
    if columns.topology.by_kind.len() < usize::from(kinds) {
        columns
            .topology
            .by_kind
            .resize_with(usize::from(kinds), Vec::new);
    }
    columns.present.0.clear();
    let decoded = &mut columns.decoded;
    decoded.ready.clear();
    decoded.pending.clear();
    // Reuse last file's actual text record storage during this parse.
    if decoded.ready.capacity() > decoded.pending.capacity() {
        std::mem::swap(&mut decoded.ready, &mut decoded.pending);
    }
    columns.properties.clear();
    columns.texts.clear();
    columns.diagnostics.clear();
    columns.acceptance = SyntaxAcceptance::Undetermined;
    columns.segments.clear();
    columns.topology.implied.latest = None;
    columns.topology.implied.previous.clear();
    columns.sets.clear();
    columns.enclosing_sets.clear();
    columns.topology.enclosing.iter_mut().for_each(Vec::clear);
    FileTreeWriter {
        tree,
        kinds,
        open: Vec::new(),
        written: Vec::new(),
        pending: Vec::new(),
        segment: Segment::File,
        segment_start: Position::from(0),
        cursor: Offset::from(0),
        state: Completion::Open,
        logical: String::new(),
        mode: Structure::Plain,
    }
}

/// Build additional structural summaries and nearest enclosing kinds in the same pass.
///
/// ```
/// use ryo_tree::{FileTree, KindSet, TreeRead as _, TreeWrite as _, tree_write::service::{finished,structured_writer}};
/// let mut tree=FileTree::default(); let mut sink=structured_writer(&mut tree, 4.into(), &[KindSet::default()]);
/// sink.enter_node(1.into(),0.into(),0.into()); sink.leave_node(1.into());
/// assert_eq!(finished(&mut sink).kind_of(0.into()),1.into());
/// ```
pub fn structured_writer<'t, I>(
    tree: &'t mut FileTree<I>,
    kinds: Count,
    sets: &[KindSet],
) -> FileTreeWriter<'t, I>
where
    I: instrumentation::Instruments,
{
    let mut writer_state = writer(tree, kinds);
    writer_state.mode = Structure::Structured;
    writer_state
        .tree
        .columns
        .enclosing_sets
        .extend_from_slice(sets);
    if writer_state.tree.columns.topology.enclosing.len() < sets.len() {
        writer_state
            .tree
            .columns
            .topology
            .enclosing
            .resize_with(sets.len(), Vec::new);
    }
    writer_state
}

/// Stage a token until the node prefix of the current segment is complete.
fn pend<I>(
    writer_state: &mut FileTreeWriter<'_, I>,
    kind: KindBits,
    field: FieldCode,
    start: Offset,
    end: Offset,
) -> Option<Position>
where
    I: instrumentation::Instruments,
{
    let node = writer_state.open.last_mut()?;
    let ordinal = node.next;
    node.next = u32::from(ordinal).saturating_add(1).into();
    let parent = node.position;
    let key = position(writer_state.pending.len());
    writer_state.pending.push(PendingToken {
        kind,
        field,
        parent,
        ordinal,
        span: writer_state.map_span(start, end),
    });
    writer_state.cursor = writer_state.cursor.max(end);
    Some(key)
}

/// Close any remaining nodes and lend the tree without copying columns.
///
/// ```
/// use ryo_tree::{FileTree, TreeRead as _, TreeWrite as _, tree_write::service::{finished,writer}};
/// let mut tree=FileTree::default(); let mut sink=writer(&mut tree,2.into());
/// sink.enter_node(1.into(),0.into(),0.into()); sink.token(0.into(),0.into(),0.into(),1.into());
/// assert_eq!(finished(&mut sink).children_of(0.into()), &[1.into()]);
/// ```
pub fn finished<'w, I>(writer_state: &'w mut FileTreeWriter<'_, I>) -> &'w FileTree<I>
where
    I: instrumentation::Instruments,
{
    if writer_state.state == Completion::Open {
        while !writer_state.open.is_empty() {
            close_node(writer_state, writer_state.cursor);
        }
        if !writer_state.pending.is_empty() {
            close_segment(writer_state);
        }
        let columns = &mut writer_state.tree.columns;
        let width = usize::from(writer_state.kinds).max(
            columns
                .topology
                .by_kind
                .iter()
                .rposition(|ids| !ids.is_empty())
                .map_or(0, |index| index + 1),
        );
        columns.present.0.clear();
        columns
            .present
            .0
            .resize(width.div_ceil(64), MaskWord::default());
        for (kind_code, _ids) in columns
            .topology
            .by_kind
            .iter()
            .enumerate()
            .filter(|(_, ids)| !ids.is_empty())
        {
            if let Some(mask) = columns.present.0.get_mut(kind_code / 64) {
                *mask = MaskWord::from(u64::from(*mask) | (1 << (kind_code % 64)));
            }
        }
        writer_state.state = Completion::Finished;
    }
    writer_state.tree
}

/// Classify the completed structure, publishing field postings in traversal order.
///
/// ```
/// use ryo_tree::{FileTree, TreeRead as _, TreeWrite as _, tree_write::service::{classify_written_fields,finished,writer}};
/// let mut tree=FileTree::default(); let mut sink=writer(&mut tree,4.into());
/// sink.enter_node(1.into(),0.into(),0.into()); sink.token(3.into(),0.into(),0.into(),1.into()); sink.leave_node(1.into());
/// classify_written_fields(&mut sink, |read,id| if read.kind_of(id)==3.into() {2.into()} else {0.into()});
/// assert_eq!(finished(&mut sink).ids_of_field(2.into()), &[1.into()]);
/// ```
pub fn classify_written_fields<I>(
    writer_state: &mut FileTreeWriter<'_, I>,
    classify: impl Fn(&FileTree<I>, Position) -> FieldCode,
) where
    I: instrumentation::Instruments,
{
    if writer_state.state == Completion::Finished {
        return;
    }
    while !writer_state.open.is_empty() {
        close_node(writer_state, writer_state.cursor);
    }
    let mut fields = std::mem::take(&mut writer_state.tree.columns.field);
    writer_state
        .tree
        .columns
        .topology
        .by_field
        .iter_mut()
        .for_each(Vec::clear);
    for (index, role) in fields.iter_mut().enumerate() {
        let id = position(index);
        let field = classify(writer_state.tree, id);
        invalidate(&mut writer_state.tree.columns);
        *role = field;
        list(
            &mut writer_state.tree.columns.topology.by_field,
            usize::from(u16::from(field)),
            id,
        );
    }
    writer_state.tree.columns.field = fields;
}

impl<I: instrumentation::Instruments> TreeWrite for FileTreeWriter<'_, I> {
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset) {
        attach_node(self, kind, field, start);
    }
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode) {
        let id = position(self.tree.columns.kind.len());
        attach_node(self, kind, field, self.cursor);
        let implied = &mut self.tree.columns.topology.implied;
        if let Some(previous) = implied.latest.replace(id) {
            implied.previous.push(previous);
        }
    }
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode) {
        self.enter_implied_node(kind, field);
        if let Some(span) = self.tree.columns.topology.span.last_mut() {
            *span = NO_SPAN;
        }
    }
    fn leave_node(&mut self, end: Offset) {
        resume(self);
        close_node(self, end);
    }
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset) {
        let pending = pend(self, kind, field, start, end);
        if let Segment::Embedded(..) = self.segment
            && let Some(key) = pending
        {
            let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
            let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
            if from <= to && to <= self.logical.len() {
                // The historical byte reader records an empty spelling for an
                // existing range that splits a character. An absent range has no record.
                let text = self.logical.get(from..to).unwrap_or_default();
                let text = append_text(&mut self.tree.columns.texts, text);
                self.tree
                    .columns
                    .decoded
                    .pending
                    .push(TextRecord { key, text });
            }
        }
    }
    fn decoded_token(
        &mut self,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
        text: NameText<'_>,
    ) {
        if let Some(key) = pend(self, kind, field, start, end) {
            let text = append_text(&mut self.tree.columns.texts, <&str>::from(text));
            self.tree
                .columns
                .decoded
                .pending
                .push(TextRecord { key, text });
        }
    }
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>) {
        let wrote = self.node_property_fmt(property, format_args!("{}", <&str>::from(text)));
        debug_assert!(wrote.is_ok(), "appending literal parser text cannot fail");
    }
    fn node_property_fmt(&mut self, property: PropertyId, text: fmt::Arguments<'_>) -> fmt::Result {
        let Some(node) = self.open.last() else {
            return Ok(());
        };
        let element = node.position;
        let columns = &mut self.tree.columns;
        let checkpoint = columns.texts.len();
        if let Err(error) = columns.texts.write_fmt(text) {
            columns.texts.truncate(checkpoint);
            return Err(error);
        }
        let key = PropertyKey { element, property };
        let record = TextRecord {
            key,
            text: checkpoint..columns.texts.len(),
        };
        match columns
            .properties
            .binary_search_by_key(&key, |existing| existing.key)
        {
            Ok(idx) => {
                if let Some(existing) = columns.properties.get_mut(idx) {
                    *existing = record;
                }
            }
            Err(idx) => columns.properties.insert(idx, record),
        }
        Ok(())
    }
    fn diagnose(&mut self, start: Offset, end: Offset, message: NameText<'_>) {
        self.diagnose_with_metadata(
            start,
            end,
            message,
            DiagnosticMetadata {
                phase: DiagnosticPhase::Parse,
                impact: TreeImpact::Incomplete,
                code: UNSPECIFIED,
            },
        );
    }
    fn diagnose_with_metadata(
        &mut self,
        start: Offset,
        end: Offset,
        message: NameText<'_>,
        metadata: DiagnosticMetadata,
    ) {
        let columns = &mut self.tree.columns;
        let text = append_text(&mut columns.texts, <&str>::from(message));
        columns.diagnostics.push(TextRecord {
            key: ReportRecord {
                span: ByteSpan { start, end },
                metadata,
            },
            text,
        });
    }
    fn set_syntax_acceptance(&mut self, acceptance: SyntaxAcceptance) {
        self.tree.columns.acceptance = acceptance;
    }
    fn embed(&mut self, host: Position, text: EmbeddedText<'_>) -> EmbeddedRoot {
        debug_assert!(
            self.open.is_empty(),
            "an embedded segment starts after its host closes"
        );
        let root = position(self.tree.columns.kind.len());
        self.segment = Segment::Embedded(host, text.mapping);
        self.segment_start = root;
        self.logical.clear();
        self.logical.push_str(<&str>::from(text.text));
        EmbeddedRoot(root)
    }
}

impl<I> fmt::Debug for FileTreeWriter<'_, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&self.tree)
            .field(&self.open.len())
            .field(&self.pending.len())
            .finish()
    }
}
