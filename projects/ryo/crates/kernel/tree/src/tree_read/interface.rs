//! Read a finished syntax tree and lazily build its indexes.

use super::types::{
    AttachedRoot, ChildOrdinal, ElementForm, FieldCode, FieldColumn, FileColumns, Implied,
    KindBits, KindSet, KindsPresent, Presence, TokenDemand, TokenProjection, TokenState,
};
use crate::tree_events::interface::TreeEventsServicePort;
use crate::tree_lookup::interface::TreeLookupServicePort;
use crate::tree_reports::interface::TreeReportsServicePort;
use ryo_table::table::types::{ByteSpan, Count, Offset, Position};
use std::fmt::Debug;

/// Read a finished syntax tree and lazily build its indexes.
pub trait TreeReadServicePort:
    TreeReportsServicePort + TreeEventsServicePort + AsRef<FileColumns> + Send + Sync + Debug + 'static
{
    /// Reader bound with this worker.
    type Lookup: TreeLookupServicePort;
    /// Lend the file query worker without its writer.
    fn lookup(&self) -> &Self::Lookup;
    /// Yield populated grammar kinds in numeric order.
    fn kinds(&self) -> impl Iterator<Item = KindBits> + '_;
    /// Check whether the grammar kind was written.
    fn presence_of(&self, kind: KindBits) -> Presence;
    /// Check for any common populated grammar kind.
    fn intersects(&self, clause: &KindsPresent) -> Presence;
    /// Release oversized backing stores between files.
    fn clear(&mut self);
    /// Begin a new file, reusing the previous parser storage.
    fn writer(&mut self, kinds: Count) -> &mut Self;
    /// Start a nodes-only visit with deferred tokens, retaining all worker buffers.
    fn nodes_only_writer(&mut self, kinds: Count, source_length: Count) -> &mut Self;
    /// Start a full visit with materialized tokens, retaining all worker buffers.
    fn tokens_writer(&mut self, kinds: Count, source_length: Count) -> &mut Self;
    /// Inspect demand before traversing the live parser's tokens.
    fn token_demand(&self) -> TokenDemand;
    /// Inspect publication of the current segment.
    fn token_state(&self) -> TokenState;
    /// Call before the first node of a segment to supply its tokens separately.
    /// Event tokens then advance the parser cursor without retaining token data.
    /// The live parser owns all omitted token data until materialization.
    fn defer_tokens(&mut self);
    /// Append one closed segment's tokens once, before starting the next segment.
    /// The mixed structure is available for classification. Call `finished` after
    /// the last segment to publish kind postings, presence and span validity.
    /// # Panics
    /// Parents and ordinals must identify distinct child slots in the current segment.
    fn materialize_tokens<'a>(
        &mut self,
        tokens: impl IntoIterator<Item = TokenProjection<'a>>,
    ) -> &Self;
    /// Record additional structural summaries and nearest enclosing kinds.
    fn structured_writer(&mut self, kinds: Count, sets: &[KindSet]) -> &mut Self;
    /// Finish and lend the current file without copying its columns.
    ///
    /// # Panics
    /// Return the field column and materialize any requested deferred tokens first.
    fn finished(&mut self) -> &Self;
    /// Close the structure and take the field column for in-place classification.
    /// Read the numbered structure while classifying, then call `publish_fields`
    /// before finishing, or start a fresh writer to abandon this file.
    ///
    /// # Panics
    /// The field column cannot be taken twice without publishing.
    #[must_use = "return the classified fields with publish_fields"]
    fn take_fields(&mut self) -> FieldColumn;
    /// Restore the classified field column and rebuild its posting lists.
    ///
    /// # Panics
    /// The writer must have a pending classification and the field count must match.
    fn publish_fields(&mut self, fields: FieldColumn);

    /// Read the compact kind-code column in position order.
    #[must_use = "the borrowed kind codes describe the tree's elements"]
    ///
    /// ```
    /// use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(4.into());
    /// sink.enter_node(3.into(),0.into(),0.into()); sink.leave_node(0.into());
    /// assert_eq!(sink.finished().kind_codes(), &[3.into()]);
    /// ```
    fn kind_codes(&self) -> &[KindBits];
    /// Report whether the finished tree contains any embedded language segments after its own elements.
    #[must_use = "Check presence before slicing tree positions to own_end."]
    ///
    /// ```
    /// use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(4.into());
    /// sink.enter_node(3.into(),0.into(),0.into()); sink.leave_node(0.into());
    /// assert_eq!(sink.finished().has_embedded_segments(), Presence::Absent);
    /// ```
    fn has_embedded_segments(&self) -> Presence;

    /// The element's kind.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.kind_of(0.into()), 3.into());
    /// ```
    fn kind_of(&self, at: Position) -> KindBits;
    /// The element's parent.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.parent_of(1.into()), 0.into());
    /// ```
    fn parent_of(&self, at: Position) -> Position;
    /// The element's byte span in the file.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// let span = tree.span_of(1.into());
    /// assert_eq!((span.start, span.end), (1.into(),3.into()));
    /// ```
    fn span_of(&self, at: Position) -> ByteSpan;
    /// The field the element fills in its parent, or `NO_FIELD`.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.field_of(1.into()), 2.into());
    /// ```
    fn field_of(&self, at: Position) -> FieldCode;
    /// The element's place among its parent's children; operators read `NodeColumn::Ordinal` through it.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.ordinal_of(1.into()), 0.into());
    /// ```
    fn ordinal_of(&self, at: Position) -> ChildOrdinal;
    /// Node or token at this segment’s first-token boundary.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.form_of(1.into()), ryo_tree::tree_read::types::ElementForm::Token);
    /// ```
    fn form_of(&self, at: Position) -> ElementForm;
    /// Whether the element is a node the grammar implies with no text.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.implied_of(0.into()), ryo_tree::tree_read::types::Implied::No);
    /// ```
    fn implied_of(&self, at: Position) -> Implied;
    /// The id after the element's last descendant node (the id after itself for a token): tokens are numbered after
    /// the nodes of their segment, so a node's subtree end counts its descendant nodes only.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.subtree_end_of(0.into()), 1.into());
    /// ```
    fn subtree_end_of(&self, at: Position) -> Position;
    /// The element's children, nodes and tokens merged in source order; an embedded root is not among its host's.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.children_of(0.into()), &[1.into()]);
    /// ```
    fn children_of(&self, at: Position) -> &[Position];
    /// The parent probe: the element's children and the embedded roots attached to it, each whose parent it is; the
    /// attached list is built on the first ask, once per file. Operators' Child reads call it.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert!(tree.child_rows(0.into()).eq([1.into()]));
    /// ```
    fn child_rows(&self, at: Position) -> impl Iterator<Item = Position> + '_;
    /// Nonzero self-parented positions with their fields, in position order. Built on first finished request.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.attached_roots(), &[]);
    /// ```
    fn attached_roots(&self) -> &[AttachedRoot];
    /// Every element of one kind, in pre-order.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.ids_of_kind(5.into()), &[1.into()]);
    /// ```
    fn ids_of_kind(&self, kind: KindBits) -> &[Position];
    /// Every element filling one field, in pre-order.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.ids_of_field(2.into()), &[1.into()]);
    /// ```
    fn ids_of_field(&self, field: FieldCode) -> &[Position];
    /// The elements that start at an offset, in element order, from the start probe (a `ColumnIndex` of the start
    /// offsets, built on the first ask, once per file); none where no element starts. The inverse of `span_of`.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert!(tree.starting_at(1.into()).eq([1.into()]));
    /// ```
    fn starting_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_;
    /// The elements that end at an offset, from the end probe, as `starting_at`.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert!(tree.ending_at(3.into()).eq([0.into(),1.into()]));
    /// ```
    fn ending_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_;
    /// The set of kinds the tree holds; a screen skips a file whose kinds a rule cannot match.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.kinds().count(), 2);
    /// ```
    fn kinds_present(&self) -> &KindsPresent;
    /// How many nodes the file segment holds, excluding embedded nodes.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(usize::from(tree.node_count()), 1);
    /// ```
    fn node_count(&self) -> Count;
    /// How many elements (nodes and tokens) the tree holds.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(usize::from(tree.element_count()), 2);
    /// ```
    fn element_count(&self) -> Count;
    /// The id after the last element of the file's own tree: the first embedded segment's root, or the element count.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::empty());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.own_end(), 2.into());
    /// ```
    fn own_end(&self) -> Position;
}
